//! Cross-platform non-blocking OS Now Playing metadata & 16x16 cover-art luma provider.
//!
//! - **macOS**: spawns bundled `taktlicht_nowplaying` Swift helper (DistributedNotificationCenter
//!   push updates + AppleScript for running Music/Spotify; no separate daemon needed).
//! - **Linux**: polls `playerctl` (MPRIS2 D-Bus standard) on a background thread.
//! - **Windows**: reads WinRT `GlobalSystemMediaTransportControlsSessionManager` on a background thread.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
#[cfg(any(target_os = "macos", target_os = "windows", test))]
use taktlicht_render::ARTWORK_LUMA_LEN;
use taktlicht_render::NowPlayingInfo;

#[derive(Debug, Default)]
pub(crate) struct NowPlayingShared {
    info: Option<NowPlayingInfo>,
    updated_at: Option<Instant>,
    last_track_key: Option<(String, String)>,
    track_change_seq: u64,
}

impl NowPlayingShared {
    pub(crate) fn apply_update(&mut self, incoming: Option<NowPlayingInfo>, now: Instant) {
        let Some(info) = incoming.filter(|i| i.has_text()) else {
            self.info = None;
            self.updated_at = None;
            return;
        };

        let key = (
            info.title.trim().to_string(),
            info.artist.trim().to_string(),
        );
        if let Some(prev_key) = &self.last_track_key {
            if prev_key != &key {
                self.track_change_seq = self.track_change_seq.saturating_add(1);
                self.last_track_key = Some(key);
            }
        } else {
            self.last_track_key = Some(key);
        }

        self.info = Some(info);
        self.updated_at = Some(now);
    }
}

pub struct NowPlayingHandle {
    shared: Arc<Mutex<NowPlayingShared>>,
    stop: Arc<AtomicBool>,
    #[cfg(target_os = "macos")]
    _guard: macos::MacOsGuard,
}

impl Drop for NowPlayingHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl NowPlayingHandle {
    /// Starts the platform Now Playing provider on a background thread.
    /// Returns `None` if unavailable on this host (app continues normally without track info).
    pub fn try_start() -> Option<Self> {
        let shared = Arc::new(Mutex::new(NowPlayingShared::default()));
        let stop = Arc::new(AtomicBool::new(false));

        #[cfg(target_os = "macos")]
        {
            match macos::start(Arc::clone(&shared), Arc::clone(&stop)) {
                Ok(guard) => Some(Self {
                    shared,
                    stop,
                    _guard: guard,
                }),
                Err(reason) => {
                    eprintln!("Taktlicht now-playing unavailable ({reason})");
                    None
                }
            }
        }

        #[cfg(target_os = "linux")]
        {
            linux::start(Arc::clone(&shared), Arc::clone(&stop));
            Some(Self { shared, stop })
        }

        #[cfg(target_os = "windows")]
        {
            windows::start(Arc::clone(&shared), Arc::clone(&stop));
            Some(Self { shared, stop })
        }

        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = (shared, stop);
            None
        }
    }

    /// Returns a live snapshot of the current track with smoothly extrapolated playback time.
    pub fn snapshot(&self, now: Instant) -> Option<NowPlayingInfo> {
        let guard = self.shared.lock().ok()?;
        let mut info = guard.info.clone()?;
        if info.is_playing
            && let Some(updated_at) = guard.updated_at
        {
            let extra = now.saturating_duration_since(updated_at).as_secs_f32();
            info.elapsed_secs += extra;
            if info.duration_secs > 0.5 {
                info.elapsed_secs = info.elapsed_secs.min(info.duration_secs);
            }
        }
        Some(info)
    }

    /// Returns `true` once whenever the OS reports a new `(title, artist)` track identity.
    pub fn take_track_changed(&self, last_seen_seq: &mut u64) -> bool {
        let Ok(guard) = self.shared.lock() else {
            return false;
        };
        if guard.track_change_seq != *last_seen_seq {
            *last_seen_seq = guard.track_change_seq;
            true
        } else {
            false
        }
    }
}

/// Parses a single JSON line emitted by `taktlicht_nowplaying` (or the Windows helper).
#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub(crate) fn parse_now_playing_json(line: &str) -> Option<NowPlayingInfo> {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let title = parse_json_string(trimmed, "title").unwrap_or_default();
    let artist = parse_json_string(trimmed, "artist").unwrap_or_default();
    let elapsed_secs = parse_json_f32(trimmed, "elapsed").unwrap_or(0.0).max(0.0);
    let duration_secs = parse_json_f32(trimmed, "duration").unwrap_or(0.0).max(0.0);
    let is_playing = parse_json_bool(trimmed, "playing").unwrap_or(false);
    let artwork_luma = parse_json_string(trimmed, "art")
        .as_deref()
        .and_then(decode_luma_hex);

    Some(NowPlayingInfo {
        title,
        artist,
        elapsed_secs,
        duration_secs,
        is_playing,
        artwork_luma,
    })
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub(crate) fn decode_luma_hex(hex: &str) -> Option<[u8; ARTWORK_LUMA_LEN]> {
    let bytes = hex.trim().as_bytes();
    if bytes.len() != ARTWORK_LUMA_LEN * 2 {
        return None;
    }
    let mut out = [0u8; ARTWORK_LUMA_LEN];
    for i in 0..ARTWORK_LUMA_LEN {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn find_json_value<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let pos = json.find(&needle)?;
    let rest = &json[pos + needle.len()..];
    let colon = rest.find(':')?;
    Some(rest[colon + 1..].trim_start())
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn parse_json_string(json: &str, key: &str) -> Option<String> {
    let val = find_json_value(json, key)?;
    let mut chars = val.chars();
    if chars.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let mut hex = String::with_capacity(4);
                    for _ in 0..4 {
                        hex.push(chars.next()?);
                    }
                    if let Ok(code) = u32::from_str_radix(&hex, 16)
                        && let Some(c) = char::from_u32(code)
                    {
                        out.push(c);
                    }
                }
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
    None
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn parse_json_f32(json: &str, key: &str) -> Option<f32> {
    let val = find_json_value(json, key)?;
    let token: String = val
        .chars()
        .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
        .collect();
    token.parse().ok()
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
fn parse_json_bool(json: &str, key: &str) -> Option<bool> {
    let val = find_json_value(json, key)?;
    if val.starts_with("true") {
        Some(true)
    } else if val.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_now_playing_json_with_artwork_and_escapes() {
        let art_hex = "7f".repeat(ARTWORK_LUMA_LEN);
        let line = format!(
            r#"{{"title":"Dayvan \"Cowboy\"","artist":"Boards of Canada","elapsed":42.5,"duration":300.0,"playing":true,"art":"{art_hex}"}}"#
        );
        let info = parse_now_playing_json(&line).unwrap();
        assert_eq!(info.title, "Dayvan \"Cowboy\"");
        assert_eq!(info.artist, "Boards of Canada");
        assert!((info.elapsed_secs - 42.5).abs() < 1e-3);
        assert!((info.duration_secs - 300.0).abs() < 1e-3);
        assert!(info.is_playing);
        assert_eq!(info.artwork_luma, Some([0x7f; ARTWORK_LUMA_LEN]));
    }

    #[test]
    fn track_change_seq_increments_only_on_real_identity_change() {
        let mut shared = NowPlayingShared::default();
        let now = Instant::now();
        let mk = |title: &str, artist: &str, elapsed: f32| NowPlayingInfo {
            title: title.into(),
            artist: artist.into(),
            elapsed_secs: elapsed,
            duration_secs: 200.0,
            is_playing: true,
            artwork_luma: None,
        };

        // Initial track sets baseline without triggering a change
        shared.apply_update(Some(mk("Song A", "Artist 1", 10.0)), now);
        assert_eq!(shared.track_change_seq, 0);

        // Position update on same track does not trigger a change
        shared.apply_update(Some(mk("Song A", "Artist 1", 25.0)), now);
        assert_eq!(shared.track_change_seq, 0);

        // New track increments sequence once
        shared.apply_update(Some(mk("Song B", "Artist 1", 1.0)), now);
        assert_eq!(shared.track_change_seq, 1);

        // Clearing (paused/stopped) does not increment
        shared.apply_update(None, now);
        assert_eq!(shared.track_change_seq, 1);
    }
}
