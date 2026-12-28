//! Windows Now Playing reader via WinRT `GlobalSystemMediaTransportControlsSessionManager`.

use super::{NowPlayingShared, parse_now_playing_json};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use taktlicht_render::NowPlayingInfo;

const WINRT_QUERY_PS: &str = r#"
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager,Windows.Media.Control,ContentType=WindowsRuntime]
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Await($WinRtTask, $ResultType) {
    $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
    $netTask = $asTask.Invoke($null, @($WinRtTask))
    $netTask.Wait(-1) | Out-Null
    $netTask.Result
}
$mgr = Await ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])
$sess = $mgr.GetCurrentSession()
if ($null -eq $sess) { exit 0 }
$props = Await ($sess.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties])
$tl = $sess.GetTimelineProperties()
$pb = $sess.GetPlaybackInfo()
$obj = [ordered]@{
    title = [string]$props.Title
    artist = [string]$props.Artist
    elapsed = [math]::Round($tl.Position.TotalSeconds, 2)
    duration = [math]::Round($tl.EndTime.TotalSeconds, 2)
    playing = ($pb.PlaybackStatus -eq 'Playing')
    art = ''
}
$obj | ConvertTo-Json -Compress
"#;

pub(crate) fn start(shared: Arc<Mutex<NowPlayingShared>>, stop: Arc<AtomicBool>) {
    let _ = thread::Builder::new()
        .name("taktlicht-nowplaying-windows".into())
        .spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let info = poll_winrt();
                if let Ok(mut guard) = shared.lock() {
                    guard.apply_update(info, Instant::now());
                }
                for _ in 0..20 {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
        });
}

fn poll_winrt() -> Option<NowPlayingInfo> {
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", WINRT_QUERY_PS])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let line = text.lines().find(|l| l.trim_start().starts_with('{'))?;
    parse_now_playing_json(line)
}
