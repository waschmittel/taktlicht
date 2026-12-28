//! Cross-platform non-blocking system audio loopback capture with graceful demo fallback.

#[cfg(not(target_os = "macos"))]
mod cpal_input;
#[cfg(target_os = "macos")]
mod macos_tap;

use std::sync::{Arc, Mutex};

const MAX_BUFFERED_SAMPLES: usize = 48_000 * 2; // cap at ~1s stereo to avoid latency buildup

#[derive(Debug, Default)]
pub struct PcmInbox {
    pub sample_rate: u32,
    pub channels: usize,
    pub samples: Vec<f32>,
}

impl PcmInbox {
    pub fn push(&mut self, samples: &[f32], channels: usize, sample_rate: u32) {
        self.sample_rate = sample_rate;
        self.channels = channels;
        if self.samples.len() + samples.len() > MAX_BUFFERED_SAMPLES {
            let excess = (self.samples.len() + samples.len()).saturating_sub(MAX_BUFFERED_SAMPLES);
            let drain_len = excess.min(self.samples.len());
            self.samples.drain(..drain_len);
        }
        self.samples.extend_from_slice(samples);
    }
}

pub struct LiveAudioHandle {
    inbox: Arc<Mutex<PcmInbox>>,
    backend_label: String,
    #[cfg(target_os = "macos")]
    _guard: macos_tap::TapGuard,
    #[cfg(not(target_os = "macos"))]
    _guard: cpal_input::CpalGuard,
}

impl LiveAudioHandle {
    pub fn try_start() -> Result<Self, String> {
        let inbox = Arc::new(Mutex::new(PcmInbox {
            sample_rate: 48_000,
            channels: 2,
            samples: Vec::with_capacity(8192),
        }));

        #[cfg(target_os = "macos")]
        {
            let (guard, label) = macos_tap::start_system_tap(Arc::clone(&inbox))?;
            Ok(Self {
                inbox,
                backend_label: label,
                _guard: guard,
            })
        }

        #[cfg(not(target_os = "macos"))]
        {
            let (guard, label) = cpal_input::start_loopback(Arc::clone(&inbox))?;
            Ok(Self {
                inbox,
                backend_label: label,
                _guard: guard,
            })
        }
    }

    pub fn label(&self) -> &str {
        &self.backend_label
    }

    /// Drains any newly arrived stereo PCM samples into `out` and returns `(channels, sample_rate)`.
    pub fn drain_into(&self, out: &mut Vec<f32>) -> (usize, u32) {
        out.clear();
        if let Ok(mut guard) = self.inbox.lock() {
            out.append(&mut guard.samples);
            (guard.channels.max(1), guard.sample_rate.max(8_000))
        } else {
            (2, 48_000)
        }
    }
}
