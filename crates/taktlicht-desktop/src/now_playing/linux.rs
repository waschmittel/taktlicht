//! Linux MPRIS2 Now Playing reader via `playerctl` on a background thread.

use super::NowPlayingShared;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use taktlicht_render::NowPlayingInfo;

pub(crate) fn start(shared: Arc<Mutex<NowPlayingShared>>, stop: Arc<AtomicBool>) {
    let _ = thread::Builder::new()
        .name("taktlicht-nowplaying-linux".into())
        .spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let info = poll_playerctl();
                if let Ok(mut guard) = shared.lock() {
                    guard.apply_update(info, Instant::now());
                }
                for _ in 0..15 {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
        });
}

fn poll_playerctl() -> Option<NowPlayingInfo> {
    let output = Command::new("playerctl")
        .args([
            "metadata",
            "--format",
            "{{status}}\t{{title}}\t{{artist}}\t{{position}}\t{{mpris:length}}",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let line = text.lines().next()?;
    let mut parts = line.split('\t');
    let status = parts.next()?.trim();
    let title = parts.next().unwrap_or_default().trim().to_string();
    let artist = parts.next().unwrap_or_default().trim().to_string();
    let pos_us: f32 = parts.next().unwrap_or("0").trim().parse().unwrap_or(0.0);
    let len_us: f32 = parts.next().unwrap_or("0").trim().parse().unwrap_or(0.0);

    if title.is_empty() && artist.is_empty() {
        return None;
    }

    Some(NowPlayingInfo {
        title,
        artist,
        elapsed_secs: (pos_us / 1_000_000.0).max(0.0),
        duration_secs: (len_us / 1_000_000.0).max(0.0),
        is_playing: status.eq_ignore_ascii_case("playing"),
        artwork_luma: None,
    })
}
