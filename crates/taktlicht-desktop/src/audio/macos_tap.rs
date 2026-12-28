//! macOS 14.2+ global system audio tap subprocess reader (`taktlicht_tap`).

use super::PcmInbox;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

pub struct TapGuard {
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl Drop for TapGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut child) = guard.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub fn find_tap_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("taktlicht_tap"));
        if let Some(root) = dir.parent().and_then(Path::parent) {
            candidates.push(root.join("macos").join("taktlicht_tap"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("macos").join("taktlicht_tap"));
        candidates.push(cwd.join("taktlicht_tap"));
    }
    candidates.into_iter().find(|path| path.is_file())
}

pub fn start_system_tap(inbox: Arc<Mutex<PcmInbox>>) -> Result<(TapGuard, String), String> {
    let bin = find_tap_binary().ok_or_else(|| {
        "taktlicht_tap helper not found (compile with: swiftc -O macos/taktlicht_tap.swift -o macos/taktlicht_tap -framework CoreAudio -framework Foundation)".to_string()
    })?;

    let mut child = Command::new(&bin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn {}: {e}", bin.display()))?;

    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "missing stderr pipe on taktlicht_tap".to_string())?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "missing stdout pipe on taktlicht_tap".to_string())?;

    // Read single JSON metadata line from stderr: {"sample_rate": 48000, "channels": 2, "format": "f32le"}
    let mut reader = BufReader::new(stderr);
    let mut header = String::new();
    let n = reader
        .read_line(&mut header)
        .map_err(|e| format!("failed reading taktlicht_tap header: {e}"))?;
    if n == 0 || header.trim_start().starts_with("ERROR:") {
        let _ = child.kill();
        let _ = child.wait();
        return Err(if header.is_empty() {
            "taktlicht_tap exited without format metadata".to_string()
        } else {
            header.trim().to_string()
        });
    }

    let sample_rate = parse_json_u32(&header, "sample_rate").unwrap_or(48_000);
    let channels = parse_json_u32(&header, "channels").unwrap_or(2).max(1) as usize;

    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop);
    let child_arc = Arc::new(Mutex::new(Some(child)));
    let child_clone = Arc::clone(&child_arc);

    thread::Builder::new()
        .name("taktlicht-tap-reader".into())
        .spawn(move || {
            let mut raw = vec![0_u8; 4096];
            let mut leftover = Vec::<u8>::with_capacity(8);
            let mut floats = Vec::<f32>::with_capacity(1024);
            while !stop_clone.load(Ordering::Relaxed) {
                match stdout.read(&mut raw) {
                    Ok(0) | Err(_) => break,
                    Ok(read_n) => {
                        leftover.extend_from_slice(&raw[..read_n]);
                        let aligned = (leftover.len() / 4) * 4;
                        if aligned > 0 {
                            floats.clear();
                            for &chunk in leftover[..aligned].as_chunks::<4>().0 {
                                floats.push(f32::from_le_bytes(chunk));
                            }
                            if let Ok(mut guard) = inbox.lock() {
                                guard.push(&floats, channels, sample_rate);
                            }
                            leftover.drain(..aligned);
                        }
                    }
                }
            }
            if let Ok(mut guard) = child_clone.lock()
                && let Some(mut c) = guard.take()
            {
                let _ = c.kill();
                let _ = c.wait();
            }
        })
        .map_err(|e| format!("failed spawning tap reader thread: {e}"))?;

    Ok((
        TapGuard {
            stop,
            child: child_arc,
        },
        format!("macOS Core Audio Tap ({sample_rate} Hz)"),
    ))
}

fn parse_json_u32(line: &str, key: &str) -> Option<u32> {
    let needle = format!("\"{key}\"");
    let pos = line.find(&needle)?;
    let rest = &line[pos + needle.len()..];
    let colon = rest.find(':')?;
    let digits: String = rest[colon + 1..]
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}
