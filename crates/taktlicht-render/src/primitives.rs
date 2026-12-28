//! GPU-ready instanced analytical SDF primitives & reusable per-frame `DrawList`.

use crate::palette::Rgba;
use bytemuck::{Pod, Zeroable};

pub const KIND_RECT: f32 = 0.0;
pub const KIND_CAPSULE: f32 = 1.0;
pub const KIND_RING: f32 = 2.0;
pub const KIND_CIRCLE: f32 = 3.0;
pub const KIND_GLYPH: f32 = 4.0;

pub const GRAD_SOLID: f32 = 0.0;
pub const GRAD_LINEAR: f32 = 1.0;
pub const GRAD_AURORA: f32 = 2.0;

/// Single 64-byte instanced SDF primitive uploaded directly to `prims.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct PrimitiveInstance {
    /// Center (rect/ring/circle) or start point (capsule) in logical pixels.
    pub p0: [f32; 2],
    /// Half-extents (rect), end point (capsule), `(radius, half_thickness)` (ring), or `(radius, 0)` (circle).
    pub p1: [f32; 2],
    /// `[kind, corner_radius_or_a0, a1, grad_mode]`.
    pub params: [f32; 4],
    pub color0: Rgba,
    pub color1: Rgba,
}

/// Reusable per-frame primitive buffer (zero heap allocations after warmup).
#[derive(Debug, Default)]
pub struct DrawList {
    pub(crate) prims: Vec<PrimitiveInstance>,
}

impl DrawList {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            prims: Vec::with_capacity(cap),
        }
    }

    pub fn clear(&mut self) {
        self.prims.clear();
    }

    pub fn len(&self) -> usize {
        self.prims.len()
    }

    pub fn is_empty(&self) -> bool {
        self.prims.is_empty()
    }

    pub fn instances(&self) -> &[PrimitiveInstance] {
        &self.prims
    }

    /// Rounded rectangle / squircle specified by top-left `(x, y)` and size `(w, h)`.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Rgba) {
        if w <= 0.0 || h <= 0.0 || color[3] <= 0.002 {
            return;
        }
        let hw = w * 0.5;
        let hh = h * 0.5;
        let r = radius.clamp(0.0, hw.min(hh));
        self.prims.push(PrimitiveInstance {
            p0: [x + hw, y + hh],
            p1: [hw, hh],
            params: [KIND_RECT, r, 0.0, GRAD_SOLID],
            color0: color,
            color1: color,
        });
    }

    /// Rounded rectangle with vertical linear gradient from `bottom_color` to `top_color`.
    /// `rect` is `[x, y, width, height]`.
    pub fn rect_vgrad(&mut self, rect: [f32; 4], radius: f32, bottom_color: Rgba, top_color: Rgba) {
        let [x, y, w, h] = rect;
        if w <= 0.0 || h <= 0.0 || (bottom_color[3] <= 0.002 && top_color[3] <= 0.002) {
            return;
        }
        let hw = w * 0.5;
        let hh = h * 0.5;
        let r = radius.clamp(0.0, hw.min(hh));
        self.prims.push(PrimitiveInstance {
            p0: [x + hw, y + hh],
            p1: [hw, hh],
            params: [KIND_RECT, r, 0.0, GRAD_LINEAR],
            color0: bottom_color,
            color1: top_color,
        });
    }

    /// Rounded-cap line segment (capsule) from `(x0, y0)` to `(x1, y1)` with stroke `thickness`.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32, color: Rgba) {
        if thickness <= 0.0 || color[3] <= 0.002 {
            return;
        }
        self.prims.push(PrimitiveInstance {
            p0: [x0, y0],
            p1: [x1, y1],
            params: [KIND_CAPSULE, thickness * 0.5, 0.0, GRAD_SOLID],
            color0: color,
            color1: color,
        });
    }

    /// Rounded-cap line segment with linear gradient `start_color` -> `end_color`.
    #[allow(clippy::too_many_arguments)]
    pub fn line_grad(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        thickness: f32,
        start_color: Rgba,
        end_color: Rgba,
    ) {
        if thickness <= 0.0 || (start_color[3] <= 0.002 && end_color[3] <= 0.002) {
            return;
        }
        self.prims.push(PrimitiveInstance {
            p0: [x0, y0],
            p1: [x1, y1],
            params: [KIND_CAPSULE, thickness * 0.5, 0.0, GRAD_LINEAR],
            color0: start_color,
            color1: end_color,
        });
    }

    /// Vertical aurora filament fading smoothly to zero alpha at both ends.
    pub fn aurora_strand(&mut self, x: f32, y_top: f32, y_bot: f32, thickness: f32, color: Rgba) {
        if thickness <= 0.0 || y_bot <= y_top || color[3] <= 0.002 {
            return;
        }
        self.prims.push(PrimitiveInstance {
            p0: [x, y_top],
            p1: [x, y_bot],
            params: [KIND_CAPSULE, thickness * 0.5, 0.0, GRAD_AURORA],
            color0: color,
            color1: color,
        });
    }

    /// Full 360-degree stroked circle ring.
    pub fn ring(&mut self, cx: f32, cy: f32, radius: f32, thickness: f32, color: Rgba) {
        if radius <= 0.0 || thickness <= 0.0 || color[3] <= 0.002 {
            return;
        }
        self.prims.push(PrimitiveInstance {
            p0: [cx, cy],
            p1: [radius, thickness * 0.5],
            params: [KIND_RING, 0.0, 0.0, GRAD_SOLID],
            color0: color,
            color1: color,
        });
    }

    /// Rounded-cap circular arc from `a0` to `a1` radians (`a1 > a0`, screen coordinates where `0 = +X, PI/2 = +Y`).
    #[allow(clippy::too_many_arguments)]
    pub fn arc(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        thickness: f32,
        a0: f32,
        a1: f32,
        color: Rgba,
    ) {
        if radius <= 0.0 || thickness <= 0.0 || a1 <= a0 || color[3] <= 0.002 {
            return;
        }
        self.prims.push(PrimitiveInstance {
            p0: [cx, cy],
            p1: [radius, thickness * 0.5],
            params: [KIND_RING, a0, a1, GRAD_SOLID],
            color0: color,
            color1: color,
        });
    }

    /// Filled anti-aliased circle / dot.
    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: Rgba) {
        if radius <= 0.0 || color[3] <= 0.002 {
            return;
        }
        self.prims.push(PrimitiveInstance {
            p0: [cx, cy],
            p1: [radius, 0.0],
            params: [KIND_CIRCLE, 0.0, 0.0, GRAD_SOLID],
            color0: color,
            color1: color,
        });
    }

    /// Alpha-masked typography glyph sampled from the GPU clock atlas.
    /// `rect` is `[x, y, width, height]` in logical pixels; `uv` is `[u0, v0, u1, v1]` in `[0, 1]`.
    pub fn glyph(&mut self, rect: [f32; 4], uv: [f32; 4], color: Rgba) {
        let [x, y, w, h] = rect;
        if w <= 0.0 || h <= 0.0 || color[3] <= 0.002 {
            return;
        }
        let hw = w * 0.5;
        let hh = h * 0.5;
        self.prims.push(PrimitiveInstance {
            p0: [x + hw, y + hh],
            p1: [hw, hh],
            params: [KIND_GLYPH, 0.0, 0.0, GRAD_SOLID],
            color0: color,
            color1: uv,
        });
    }
}
