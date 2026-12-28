//! Headless local UDP audio bridge (`taktlicht --audio-bridge`) for sandboxed screensaver
//! extensions (macOS `TaktlichtSaver.appex`).
//!
//! Captures system audio in the user's normal login session (where macOS Core Audio Process Tap
//! permission lives) and forwards compact stereo `f32le` datagrams to `127.0.0.1:<port>` only
//! while audio is active.

use crate::audio::LiveAudioHandle;
use std::net::UdpSocket;
use std::thread;
use std::time::Duration;

pub const DEFAULT_BRIDGE_PORT: u16 = 47_620;
pub const BRIDGE_MAGIC: &[u8; 4] = b"TKLT";
const HEADER_LEN: usize = 8;
const MAX_FLOATS_PER_PACKET: usize = 512; // 256 stereo frames = 2048 payload bytes

/// Encodes one PCM chunk into a `TKLT` UDP datagram (`8`-byte header + `f32le` payload).
pub fn encode_pcm_packet(samples: &[f32], channels: usize, sample_rate: u32, out: &mut Vec<u8>) {
    out.clear();
    let count = samples.len().min(MAX_FLOATS_PER_PACKET);
    out.reserve(HEADER_LEN + count * 4);
    out.extend_from_slice(BRIDGE_MAGIC);
    let ch_u16 = (channels.clamp(1, 8)) as u16;
    let sr_div10 = ((sample_rate / 10).clamp(800, u16::MAX as u32)) as u16;
    out.extend_from_slice(&ch_u16.to_le_bytes());
    out.extend_from_slice(&sr_div10.to_le_bytes());
    for &s in &samples[..count] {
        out.extend_from_slice(&s.to_le_bytes());
    }
}

/// Decodes a `TKLT` UDP datagram back into `(channels, sample_rate, samples)`.
#[cfg(test)]
pub fn decode_pcm_packet(packet: &[u8]) -> Option<(usize, u32, Vec<f32>)> {
    if packet.len() < HEADER_LEN || &packet[0..4] != BRIDGE_MAGIC {
        return None;
    }
    let channels = u16::from_le_bytes([packet[4], packet[5]]) as usize;
    let sample_rate = u16::from_le_bytes([packet[6], packet[7]]) as u32 * 10;
    if channels == 0 || sample_rate < 8_000 {
        return None;
    }
    let payload = &packet[HEADER_LEN..];
    if !payload.len().is_multiple_of(4) {
        return None;
    }
    let samples = payload
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| f32::from_le_bytes(b))
        .collect();
    Some((channels, sample_rate, samples))
}

/// Runs the headless system-audio bridge loop until terminated (`SIGINT`/`SIGTERM`).
pub fn run_audio_bridge(port: u16) -> Result<(), String> {
    let live = LiveAudioHandle::try_start()?;
    let sock = UdpSocket::bind("127.0.0.1:0")
        .map_err(|e| format!("failed to bind loopback UDP socket: {e}"))?;
    let dest = format!("127.0.0.1:{port}");
    eprintln!(
        "Taktlicht audio bridge active: {} -> udp://{dest}",
        live.label()
    );

    let mut pcm = Vec::<f32>::with_capacity(4096);
    let mut packet = Vec::<u8>::with_capacity(HEADER_LEN + MAX_FLOATS_PER_PACKET * 4);
    let mut tail_silent_ticks = 0u32;

    loop {
        let (ch, sr) = live.drain_into(&mut pcm);
        if !pcm.is_empty() {
            let peak = pcm.iter().fold(0.0_f32, |acc, &s| acc.max(s.abs()));
            if peak > 1e-4 {
                tail_silent_ticks = 12;
            }
            if tail_silent_ticks > 0 {
                if peak <= 1e-4 {
                    tail_silent_ticks -= 1;
                }
                for chunk in pcm.chunks(MAX_FLOATS_PER_PACKET) {
                    encode_pcm_packet(chunk, ch, sr, &mut packet);
                    let _ = sock.send_to(&packet, &dest);
                }
            }
        }
        thread::sleep(Duration::from_millis(12));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_bridge_packet_round_trips() {
        let samples = [0.25_f32, -0.5, 0.75, -0.125];
        let mut buf = Vec::new();
        encode_pcm_packet(&samples, 2, 48_000, &mut buf);
        let (ch, sr, decoded) = decode_pcm_packet(&buf).expect("valid packet");
        assert_eq!(ch, 2);
        assert_eq!(sr, 48_000);
        assert_eq!(decoded, samples);
        assert!(decode_pcm_packet(b"BAD!").is_none());
    }
}
