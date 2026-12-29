//! High-efficiency `wgpu` renderer (Metal / DX12 / Vulkan / GLES3):
//! - `OLED Pure`: 1 instanced SDF draw call directly to the swapchain.
//! - `CRT` / `VFD`: scene -> 1/8-res bilinear bloom -> single-pass post shader (3 draw calls total).
//! - `CRT + Phosphor`: adds a fixed-30Hz ping-pong trail pass (ProMotion-safe, true `#000000` clamp).

use crate::DisplayMode;
use crate::clock::{rasterize_clock_atlas, recommended_atlas_cell_px};
use crate::primitives::{DrawList, PrimitiveInstance};
use bytemuck::{Pod, Zeroable};

const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const INITIAL_INSTANCE_CAP: usize = 2048;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SceneUniforms {
    viewport: [f32; 2],
    target_is_srgb: f32,
    _pad: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct PostUniforms {
    viewport: [f32; 2],
    inv_src_size: [f32; 2],
    mode: u32,
    target_is_srgb: u32,
    trail_decay: f32,
    stamp_scene: f32,
    scan_pitch: f32,
    mesh_pitch: f32,
    _pad0: f32,
    _pad1: f32,
}

/// Computes physical-pixel pitches for CRT scanlines and VFD diamond anode mesh from the
/// display's logical size and DPI scale factor (`phys / logical`).
///
/// Working in logical dp/pt naturally compensates for both high-DPI mobile panels (400–500 PPI)
/// and closer handheld viewing distances, while preserving the desktop/laptop look on 1× and 2×
/// monitors (e.g. MacBook Pro 14").
pub(crate) fn compute_display_pitches(
    phys_w: u32,
    phys_h: u32,
    logical_w: f32,
    logical_h: f32,
) -> (f32, f32) {
    let pw = phys_w.max(1) as f32;
    let ph = phys_h.max(1) as f32;
    let lw = logical_w.max(1.0);
    let lh = logical_h.max(1.0);
    let scale = (pw / lw).clamp(0.5, 6.0);
    let logical_min = lw.min(lh);

    // Logical dp/pt pitch: scales gently with display size, with a handheld floor so small
    // high-DPI phones stay crisp and legible in both portrait and landscape orientations.
    let scan_logical = (logical_min / 280.0).clamp(2.8, 5.0);
    let mesh_logical = (logical_min / 155.0).clamp(4.8, 7.5);

    let scan_pitch = (scan_logical * scale).clamp(3.0, 14.0);
    let mesh_pitch = (mesh_logical * scale).clamp(5.0, 22.0);
    let _ = ph;
    (scan_pitch, mesh_pitch)
}

struct OffscreenTargets {
    width: u32,
    height: u32,
    scene_view: wgpu::TextureView,
    bloom_view: wgpu::TextureView,
    trail_views: [wgpu::TextureView; 2],
    /// Dedicated bind group for `fs_downsample` (binds a 1x1 dummy in the bloom slot so `bloom_view` is exclusively COLOR_TARGET).
    downsample_bg: wgpu::BindGroup,
    /// Bind groups reading `trail_views[0]` or `trail_views[1]` (used by `fs_trail_update` and `fs_composite`).
    post_bind_groups: [wgpu::BindGroup; 2],
    active_trail: usize,
    needs_trail_clear: bool,
}

pub struct GpuRenderer {
    surface_format: wgpu::TextureFormat,
    surface_is_srgb: bool,

    prim_pipeline_surface: wgpu::RenderPipeline,
    prim_pipeline_offscreen: wgpu::RenderPipeline,
    downsample_pipeline: wgpu::RenderPipeline,
    trail_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,

    scene_uniform_buf: wgpu::Buffer,
    scene_bind_group_layout: wgpu::BindGroupLayout,
    scene_bind_group: wgpu::BindGroup,
    glyph_atlas_cell_px: u32,
    post_uniform_buf: wgpu::Buffer,
    post_bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,

    instance_buf: wgpu::Buffer,
    instance_cap: usize,

    offscreen: OffscreenTargets,
    phosphor_acc: f32,
    last_mode: DisplayMode,
}

impl GpuRenderer {
    pub fn new(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let surface_is_srgb = surface_format.is_srgb();

        let prims_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("taktlicht.prims.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/prims.wgsl").into()),
        });
        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("taktlicht.post.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/post.wgsl").into()),
        });

        let scene_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("taktlicht.scene_uniforms"),
            size: std::mem::size_of::<SceneUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("taktlicht.linear_clamp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let scene_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("taktlicht.scene_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let placeholder_glyph = create_dummy_r8_view(device);
        let scene_bind_group = create_scene_bind_group(
            device,
            &scene_bgl,
            &scene_uniform_buf,
            &sampler,
            &placeholder_glyph,
        );

        let prim_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("taktlicht.prim_layout"),
            bind_group_layouts: &[Some(&scene_bgl)],
            immediate_size: 0,
        });

        let prim_pipeline_surface =
            create_prim_pipeline(device, &prim_layout, &prims_shader, surface_format);
        let prim_pipeline_offscreen =
            create_prim_pipeline(device, &prim_layout, &prims_shader, OFFSCREEN_FORMAT);

        let post_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("taktlicht.post_uniforms"),
            size: std::mem::size_of::<PostUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let tex_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };

        let post_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("taktlicht.post_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    tex_entry(2),
                    tex_entry(3),
                    tex_entry(4),
                ],
            });

        let post_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("taktlicht.post_layout"),
            bind_group_layouts: &[Some(&post_bind_group_layout)],
            immediate_size: 0,
        });

        let downsample_pipeline = create_post_pipeline(
            device,
            &post_layout,
            &post_shader,
            "fs_downsample",
            OFFSCREEN_FORMAT,
        );
        let trail_pipeline = create_post_pipeline(
            device,
            &post_layout,
            &post_shader,
            "fs_trail_update",
            OFFSCREEN_FORMAT,
        );
        let composite_pipeline = create_post_pipeline(
            device,
            &post_layout,
            &post_shader,
            "fs_composite",
            surface_format,
        );

        let instance_buf = create_instance_buffer(device, INITIAL_INSTANCE_CAP);
        let offscreen = create_offscreen_targets(
            device,
            &post_bind_group_layout,
            &post_uniform_buf,
            &sampler,
            width.max(1),
            height.max(1),
        );

        Self {
            surface_format,
            surface_is_srgb,
            prim_pipeline_surface,
            prim_pipeline_offscreen,
            downsample_pipeline,
            trail_pipeline,
            composite_pipeline,
            scene_uniform_buf,
            scene_bind_group_layout: scene_bgl,
            scene_bind_group,
            glyph_atlas_cell_px: 0,
            post_uniform_buf,
            post_bind_group_layout,
            sampler,
            instance_buf,
            instance_cap: INITIAL_INSTANCE_CAP,
            offscreen,
            phosphor_acc: 0.0,
            last_mode: DisplayMode::OledPure,
        }
    }

    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.surface_format
    }

    pub fn reset_trails(&mut self) {
        self.offscreen.needs_trail_clear = true;
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.offscreen.width == w && self.offscreen.height == h {
            return;
        }
        self.offscreen = create_offscreen_targets(
            device,
            &self.post_bind_group_layout,
            &self.post_uniform_buf,
            &self.sampler,
            w,
            h,
        );
    }

    /// Renders `draw_list` (in logical `logical_w x logical_h` pixels) onto `target_view` using `display_mode`.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        phys_w: u32,
        phys_h: u32,
        logical_w: f32,
        logical_h: f32,
        display_mode: DisplayMode,
        dt: f32,
        draw_list: &DrawList,
    ) {
        self.resize(device, phys_w, phys_h);
        self.ensure_glyph_atlas(device, queue, phys_h);

        if display_mode != self.last_mode {
            self.last_mode = display_mode;
            self.offscreen.needs_trail_clear = true;
            self.phosphor_acc = 0.0;
        }

        // Grow instance buffer only when needed (amortized zero-alloc)
        let inst_count = draw_list.len();
        if inst_count > self.instance_cap {
            let new_cap = inst_count.next_power_of_two();
            self.instance_buf = create_instance_buffer(device, new_cap);
            self.instance_cap = new_cap;
        }
        if inst_count > 0 {
            queue.write_buffer(
                &self.instance_buf,
                0,
                bytemuck::cast_slice(draw_list.instances()),
            );
        }

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("taktlicht.frame"),
        });

        // Fast path for OLED Pure: 1 single draw call straight to swapchain!
        if display_mode == DisplayMode::OledPure {
            let scene_u = SceneUniforms {
                viewport: [logical_w.max(1.0), logical_h.max(1.0)],
                target_is_srgb: if self.surface_is_srgb { 1.0 } else { 0.0 },
                _pad: 0.0,
            };
            queue.write_buffer(&self.scene_uniform_buf, 0, bytemuck::bytes_of(&scene_u));

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("taktlicht.oled_direct"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if inst_count > 0 {
                pass.set_pipeline(&self.prim_pipeline_surface);
                pass.set_bind_group(0, &self.scene_bind_group, &[]);
                pass.set_vertex_buffer(0, self.instance_buf.slice(..));
                pass.draw(0..6, 0..inst_count as u32);
            }
            drop(pass);
            queue.submit(std::iter::once(encoder.finish()));
            return;
        }

        // Offscreen path (CRT, CRT + Phosphor, VFD):
        // 1) Crisp primitives -> scene_tex (sRGB perceptual space)
        let scene_u = SceneUniforms {
            viewport: [logical_w.max(1.0), logical_h.max(1.0)],
            target_is_srgb: 0.0,
            _pad: 0.0,
        };
        queue.write_buffer(&self.scene_uniform_buf, 0, bytemuck::bytes_of(&scene_u));

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("taktlicht.scene_offscreen"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.offscreen.scene_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if inst_count > 0 {
                pass.set_pipeline(&self.prim_pipeline_offscreen);
                pass.set_bind_group(0, &self.scene_bind_group, &[]);
                pass.set_vertex_buffer(0, self.instance_buf.slice(..));
                pass.draw(0..6, 0..inst_count as u32);
            }
        }

        // Clear trail textures on mode/visualizer switch
        if self.offscreen.needs_trail_clear {
            for tv in &self.offscreen.trail_views {
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("taktlicht.trail_clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: tv,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            }
            self.offscreen.needs_trail_clear = false;
        }

        // Fixed 30Hz decay step for CRT + Phosphor (ProMotion-safe!)
        let mut do_trail_tick = false;
        if display_mode == DisplayMode::CrtPhosphor {
            self.phosphor_acc += dt.clamp(0.0, 0.05);
            if self.phosphor_acc >= 1.0 / 30.0 {
                self.phosphor_acc %= 1.0 / 30.0;
                do_trail_tick = true;
            }
        }

        let (scan_pitch, mesh_pitch) =
            compute_display_pitches(phys_w, phys_h, logical_w, logical_h);
        let post_u = PostUniforms {
            viewport: [phys_w.max(1) as f32, phys_h.max(1) as f32],
            inv_src_size: [1.0 / phys_w.max(1) as f32, 1.0 / phys_h.max(1) as f32],
            mode: display_mode.shader_id(),
            target_is_srgb: u32::from(self.surface_is_srgb),
            trail_decay: 0.84,
            stamp_scene: 1.0,
            scan_pitch,
            mesh_pitch,
            _pad0: 0.0,
            _pad1: 0.0,
        };
        queue.write_buffer(&self.post_uniform_buf, 0, bytemuck::bytes_of(&post_u));

        // 2) Downsample scene_tex -> 1/8-res bloom_tex
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("taktlicht.bloom_downsample"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.offscreen.bloom_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.downsample_pipeline);
            pass.set_bind_group(0, &self.offscreen.downsample_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // 3) (CRT + Phosphor only, on 30Hz ticks) Ping-pong trail update
        if do_trail_tick {
            let src_idx = self.offscreen.active_trail;
            let dst_idx = 1 - src_idx;
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("taktlicht.trail_update"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.offscreen.trail_views[dst_idx],
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.trail_pipeline);
                pass.set_bind_group(0, &self.offscreen.post_bind_groups[src_idx], &[]);
                pass.draw(0..3, 0..1);
            }
            self.offscreen.active_trail = dst_idx;
        }

        // 4) Composite scene + bloom + (optional trail) + CRT/VFD overlay -> swapchain
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("taktlicht.post_composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.composite_pipeline);
            pass.set_bind_group(
                0,
                &self.offscreen.post_bind_groups[self.offscreen.active_trail],
                &[],
            );
            pass.draw(0..3, 0..1);
        }

        queue.submit(std::iter::once(encoder.finish()));
    }

    fn ensure_glyph_atlas(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, phys_h: u32) {
        let desired = recommended_atlas_cell_px(phys_h);
        if self.glyph_atlas_cell_px == desired {
            return;
        }
        let (atlas_w, atlas_h, pixels) = rasterize_clock_atlas(desired);
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("taktlicht.clock_glyph_atlas"),
            size: wgpu::Extent3d {
                width: atlas_w,
                height: atlas_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas_w),
                rows_per_image: Some(atlas_h),
            },
            wgpu::Extent3d {
                width: atlas_w,
                height: atlas_h,
                depth_or_array_layers: 1,
            },
        );
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.scene_bind_group = create_scene_bind_group(
            device,
            &self.scene_bind_group_layout,
            &self.scene_uniform_buf,
            &self.sampler,
            &view,
        );
        self.glyph_atlas_cell_px = desired;
    }
}

fn create_dummy_r8_view(device: &wgpu::Device) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("taktlicht.clock_glyph_placeholder"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn create_scene_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    glyph_view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("taktlicht.scene_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(glyph_view),
            },
        ],
    })
}

fn create_instance_buffer(device: &wgpu::Device, cap: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("taktlicht.instances"),
        size: (cap * std::mem::size_of::<PrimitiveInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_prim_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        0 => Float32x2,
        1 => Float32x2,
        2 => Float32x4,
        3 => Float32x4,
        4 => Float32x4,
    ];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("taktlicht.prim_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<PrimitiveInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &ATTRS,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn create_post_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    fs_entry: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs_entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_fullscreen"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn create_offscreen_targets(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    sampler: &wgpu::Sampler,
    width: u32,
    height: u32,
) -> OffscreenTargets {
    let mk_tex = |label: &str, w: u32, h: u32| {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        tex.create_view(&wgpu::TextureViewDescriptor::default())
    };

    let scene_view = mk_tex("taktlicht.scene_tex", width, height);
    let bloom_view = mk_tex(
        "taktlicht.bloom_tex",
        (width / 8).max(16),
        (height / 8).max(16),
    );
    let dummy_view = mk_tex("taktlicht.dummy_1x1", 1, 1);
    let trail_0 = mk_tex("taktlicht.trail_0", width, height);
    let trail_1 = mk_tex("taktlicht.trail_1", width, height);

    let mk_bg = |label: &str, bloom_slot: &wgpu::TextureView, trail_slot: &wgpu::TextureView| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&scene_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(bloom_slot),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(trail_slot),
                },
            ],
        })
    };

    let downsample_bg = mk_bg("taktlicht.downsample_bg", &dummy_view, &dummy_view);
    let bg0 = mk_bg("taktlicht.post_bg_0", &bloom_view, &trail_0);
    let bg1 = mk_bg("taktlicht.post_bg_1", &bloom_view, &trail_1);

    OffscreenTargets {
        width,
        height,
        scene_view,
        bloom_view,
        trail_views: [trail_0, trail_1],
        downsample_bg,
        post_bind_groups: [bg0, bg1],
        active_trail: 0,
        needs_trail_clear: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClockTime, PaletteId, VisualizerId, render_visualizer};
    use taktlicht_dsp::{Analyzer, GrooveKind};

    #[test]
    fn wgpu_shaders_and_all_display_modes_execute_cleanly() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            }))
        else {
            // Skip cleanly on headless CI machines with no GPU adapter
            return;
        };

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("taktlicht.test_device"),
            required_features: wgpu::Features::empty(),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .expect("request_device");

        let format = wgpu::TextureFormat::Bgra8UnormSrgb;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("taktlicht.test_target"),
            size: wgpu::Extent3d {
                width: 320,
                height: 200,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());

        let mut renderer = GpuRenderer::new(&device, format, 320, 200);
        let mut analyzer = Analyzer::new(48_000, 1_700_000_040.0);
        let frame = analyzer.step_demo(0.04, 1_700_000_040.0, GrooveKind::Synthwave);
        let ctx = crate::RenderContext {
            width: 320.0,
            height: 200.0,
            clock: ClockTime {
                hour: 20,
                minute: 30,
            },
            palette: PaletteId::Synthwave.palette(),
            vu_bands: 24,
        };
        let mut list = DrawList::with_capacity(512);
        for vis in [
            VisualizerId::V00VerticalSquircleVu,
            VisualizerId::V30AmbientClockHalo,
            VisualizerId::V38PerimeterFrameClock,
        ] {
            render_visualizer(vis, &mut list, &frame, &ctx);
            for mode in DisplayMode::ALL {
                renderer.render(
                    &device, &queue, &view, 320, 200, 320.0, 200.0, mode, 0.04, &list,
                );
                renderer.render(
                    &device, &queue, &view, 320, 200, 320.0, 200.0, mode, 0.04, &list,
                );
            }
        }
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("device poll");
    }

    #[test]
    fn wgpu_clock_renders_visible_glyphs_on_pure_black_background() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            }))
        else {
            return;
        };

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("taktlicht.clock_test_device"),
            required_features: wgpu::Features::empty(),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .expect("request_device");

        let w: u32 = 1024;
        let h: u32 = 640;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("taktlicht.clock_test_target"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());

        let mut renderer = GpuRenderer::new(&device, format, w, h);
        let mut analyzer = Analyzer::new(48_000, 1_700_000_040.0);
        let frame = analyzer.step_demo(0.04, 1_700_000_040.0, GrooveKind::House);
        let ctx = crate::RenderContext {
            width: w as f32,
            height: h as f32,
            clock: ClockTime {
                hour: 23,
                minute: 48,
            },
            palette: PaletteId::StudioGreen.palette(),
            vu_bands: 24,
        };
        let mut list = DrawList::with_capacity(512);
        render_visualizer(VisualizerId::V30AmbientClockHalo, &mut list, &frame, &ctx);
        renderer.render(
            &device,
            &queue,
            &view,
            w,
            h,
            w as f32,
            h as f32,
            DisplayMode::OledPure,
            0.016,
            &list,
        );

        let bytes_per_row = w * 4;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("taktlicht.clock_readback"),
            size: (bytes_per_row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(std::iter::once(enc.finish()));

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("device poll");
        rx.recv().unwrap().unwrap();
        let data = slice.get_mapped_range().expect("mapped range");

        // Corner must remain exact OLED pitch black
        assert_eq!(&data[0..3], &[0, 0, 0], "corner must be exact #000000");

        // Center region containing the clock must have bright white/green glyph pixels
        let mut lit_center = 0usize;
        for py in (h / 2 - 80)..(h / 2 + 80) {
            for px in (w / 2 - 180)..(w / 2 + 180) {
                let idx = ((py * w + px) * 4) as usize;
                if data[idx] > 180 || data[idx + 1] > 180 {
                    lit_center += 1;
                }
            }
        }
        assert!(
            lit_center > 400,
            "clock glyphs must render visibly in the center (got {lit_center} lit px)"
        );

        // Optional visual inspection dump when TAKTLIGHT_DUMP_PPM is set
        if let Ok(path) = std::env::var("TAKTLIGHT_DUMP_PPM") {
            let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
            ppm.reserve((w * h * 3) as usize);
            for rgba in data.as_chunks::<4>().0 {
                ppm.extend_from_slice(&rgba[0..3]);
            }
            let _ = std::fs::write(path, ppm);
        }
    }

    #[test]
    fn display_pitches_preserve_laptop_look_and_stay_legible_on_mobile() {
        // MacBook Pro 14" (3024x1964 @ 2x -> 1512x982 logical)
        let (mbp_scan, mbp_mesh) = compute_display_pitches(3024, 1964, 1512.0, 982.0);
        assert!(
            (6.0..=8.0).contains(&mbp_scan),
            "MBP 14 CRT scanline pitch should stay ~7 px, got {mbp_scan}"
        );
        assert!(
            (11.0..=14.0).contains(&mbp_mesh),
            "MBP 14 VFD mesh pitch should stay ~12.7 px, got {mbp_mesh}"
        );

        // Pixel 9 Pro portrait & landscape (960x2142 @ 2.25x -> 426.7x952 logical)
        let (mob_p_scan, mob_p_mesh) = compute_display_pitches(960, 2142, 426.7, 952.0);
        let (mob_l_scan, mob_l_mesh) = compute_display_pitches(2142, 960, 952.0, 426.7);
        assert!(
            mob_p_scan >= 6.0 && mob_l_scan >= 6.0,
            "mobile CRT scanlines must stay legible in both orientations: portrait={mob_p_scan}, landscape={mob_l_scan}"
        );
        assert!(
            mob_p_mesh >= 10.0 && mob_l_mesh >= 10.0,
            "mobile VFD mesh must stay legible in both orientations: portrait={mob_p_mesh}, landscape={mob_l_mesh}"
        );
        assert!(
            (mob_p_scan - mob_l_scan).abs() < 0.05 && (mob_p_mesh - mob_l_mesh).abs() < 0.05,
            "portrait and landscape pitches should match on the same phone"
        );
    }
}
