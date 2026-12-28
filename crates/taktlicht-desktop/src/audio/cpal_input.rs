//! Windows WASAPI loopback & Linux PipeWire/PulseAudio monitor capture via `cpal`.

use super::PcmInbox;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex};

pub struct CpalGuard {
    _stream: cpal::Stream,
}

pub fn start_loopback(inbox: Arc<Mutex<PcmInbox>>) -> Result<(CpalGuard, String), String> {
    let host = cpal::default_host();

    // On Windows (WASAPI), opening an input stream on the default *output* device enables loopback!
    // On Linux (PipeWire/PulseAudio), look for a `.monitor` input device first, else default input.
    #[cfg(target_os = "windows")]
    let device = host
        .default_output_device()
        .ok_or_else(|| "no default WASAPI output device for loopback".to_string())?;

    #[cfg(not(target_os = "windows"))]
    let device = host
        .input_devices()
        .ok()
        .and_then(|mut devs| {
            devs.find(|d| {
                d.description()
                    .map(|desc| desc.name().to_ascii_lowercase().contains("monitor"))
                    .unwrap_or(false)
            })
        })
        .or_else(|| host.default_input_device())
        .ok_or_else(|| "no audio monitor/input device found".to_string())?;

    let dev_name = device
        .description()
        .map(|desc| desc.name().to_string())
        .unwrap_or_else(|_| "System Audio".to_string());

    #[cfg(target_os = "windows")]
    let supported = device
        .default_output_config()
        .map_err(|e| format!("failed reading WASAPI output config: {e}"))?;

    #[cfg(not(target_os = "windows"))]
    let supported = device
        .default_input_config()
        .map_err(|e| format!("failed reading input config: {e}"))?;

    let channels = supported.channels() as usize;
    let sample_rate = supported.sample_rate();
    let err_fn = |err| eprintln!("audio stream error: {err}");

    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => {
            let inbox_c = Arc::clone(&inbox);
            device.build_input_stream(
                supported.into(),
                move |data: &[f32], _| {
                    if let Ok(mut g) = inbox_c.lock() {
                        g.push(data, channels, sample_rate);
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::I16 => {
            let inbox_c = Arc::clone(&inbox);
            device.build_input_stream(
                supported.into(),
                move |data: &[i16], _| {
                    let conv: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                    if let Ok(mut g) = inbox_c.lock() {
                        g.push(&conv, channels, sample_rate);
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let inbox_c = Arc::clone(&inbox);
            device.build_input_stream(
                supported.into(),
                move |data: &[u16], _| {
                    let conv: Vec<f32> = data.iter().map(|&s| (s as f32 / 32768.0) - 1.0).collect();
                    if let Ok(mut g) = inbox_c.lock() {
                        g.push(&conv, channels, sample_rate);
                    }
                },
                err_fn,
                None,
            )
        }
        other => return Err(format!("unsupported sample format: {other:?}")),
    }
    .map_err(|e| format!("failed building audio stream: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("failed starting audio stream: {e}"))?;

    Ok((
        CpalGuard { _stream: stream },
        format!("{dev_name} ({sample_rate} Hz)"),
    ))
}
