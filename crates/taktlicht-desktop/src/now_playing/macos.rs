//! macOS system-wide Now Playing reader (`libtaktlicht_nowplaying.dylib` hosted via `/usr/bin/perl`).
//!
//! Starting in macOS 15.4, `mediaremoted` restricts `MediaRemote.framework` to Apple platform
//! binaries. Hosting our small Swift dylib inside `/usr/bin/perl -MDynaLoader` grants full
//! system-wide Now Playing + artwork access across all apps (Safari, Chrome, YouTube, Apple Music,
//! Spotify, Tidal, VLC, etc.) without disabling SIP or prompting for Automation permissions.

use super::{NowPlayingShared, parse_now_playing_json};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

const PERL_HOST_SCRIPT: &str = r#"
use DynaLoader;
my $lib = $ARGV[0] or die "missing dylib path";
my $h = DynaLoader::dl_load_file($lib, 0) or die DynaLoader::dl_error();
my $sym = DynaLoader::dl_find_symbol($h, "taktlicht_nowplaying_run") or die "missing symbol";
DynaLoader::dl_install_xsub("taktlicht_nowplaying_run", $sym);
taktlicht_nowplaying_run();
"#;

pub(crate) struct MacOsGuard {
    child: Arc<Mutex<Option<Child>>>,
}

impl Drop for MacOsGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut child) = guard.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn find_helper_dylib() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("libtaktlicht_nowplaying.dylib"));
        if let Some(root) = dir.parent().and_then(Path::parent) {
            candidates.push(root.join("macos").join("libtaktlicht_nowplaying.dylib"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("macos").join("libtaktlicht_nowplaying.dylib"));
        candidates.push(cwd.join("libtaktlicht_nowplaying.dylib"));
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .map(|path| std::fs::canonicalize(&path).unwrap_or(path))
}

pub(crate) fn start(
    shared: Arc<Mutex<NowPlayingShared>>,
    stop: Arc<AtomicBool>,
) -> Result<MacOsGuard, String> {
    let dylib = find_helper_dylib().ok_or_else(|| {
        "libtaktlicht_nowplaying.dylib helper not found (run ./build.sh to compile it)".to_string()
    })?;

    let mut child = Command::new("/usr/bin/perl")
        .arg("-e")
        .arg(PERL_HOST_SCRIPT)
        .arg(&dylib)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("failed to spawn /usr/bin/perl for {}: {e}", dylib.display()))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "missing stdout pipe on now-playing helper".to_string())?;

    let child_arc = Arc::new(Mutex::new(Some(child)));
    let child_clone = Arc::clone(&child_arc);

    thread::Builder::new()
        .name("taktlicht-nowplaying-macos".into())
        .spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            while !stop.load(Ordering::Relaxed) {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let parsed = parse_now_playing_json(&line);
                        if let Ok(mut guard) = shared.lock() {
                            guard.apply_update(parsed, Instant::now());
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
        .map_err(|e| format!("failed spawning now-playing reader thread: {e}"))?;

    Ok(MacOsGuard { child: child_arc })
}
