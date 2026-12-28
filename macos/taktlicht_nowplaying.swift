// taktlicht_nowplaying.swift — System-wide macOS Now Playing & 16x16 cover-art luma streamer.
//
// Compiled as a dynamic library (`macos/libtaktlicht_nowplaying.dylib`) and invoked by
// `taktlicht` via `/usr/bin/perl -MDynaLoader` so macOS 15.4+ `mediaremoted` permits
// system-wide Now Playing queries across ALL apps (Safari, Chrome, YouTube, Apple Music,
// Spotify, Tidal, Podcasts, VLC, etc.) without disabling SIP or requiring Automation prompts.
// Falls back to running Music/Spotify AppleScript if MediaRemote returns no metadata.
//
// Emits newline-delimited JSON to stdout:
//   {"title":"...","artist":"...","elapsed":12.3,"duration":240.0,"playing":true,"art":"<512 hex>"}
//
// Compile:
//   swiftc -O -warnings-as-errors -emit-library -module-cache-path /tmp/swift-module-cache \
//     macos/taktlicht_nowplaying.swift -o macos/libtaktlicht_nowplaying.dylib \
//     -framework AppKit -framework CoreGraphics -framework Foundation

import AppKit
import CoreGraphics
import Darwin
import Foundation

private struct TrackSnapshot: Equatable {
    var title: String
    var artist: String
    var elapsed: Double
    var duration: Double
    var playing: Bool
    var artHex: String

    static let empty = TrackSnapshot(
        title: "",
        artist: "",
        elapsed: 0.0,
        duration: 0.0,
        playing: false,
        artHex: ""
    )
}

private func jsonEscape(_ s: String) -> String {
    var out = String()
    out.reserveCapacity(s.count + 8)
    for scalar in s.unicodeScalars {
        switch scalar {
        case "\"": out.append("\\\"")
        case "\\": out.append("\\\\")
        case "\n": out.append("\\n")
        case "\r": out.append("\\r")
        case "\t": out.append("\\t")
        default:
            if scalar.value < 0x20 {
                out.append(String(format: "\\u%04x", scalar.value))
            } else {
                out.unicodeScalars.append(scalar)
            }
        }
    }
    return out
}

private func downsampleToLumaHex(imageData: Data) -> String {
    guard let nsImage = NSImage(data: imageData) else { return "" }
    var rect = NSRect(x: 0, y: 0, width: 16, height: 16)
    guard let cgImage = nsImage.cgImage(forProposedRect: &rect, context: nil, hints: nil) else {
        return ""
    }
    let width = 16
    let height = 16
    var pixels = [UInt8](repeating: 0, count: width * height)
    let colorSpace = CGColorSpaceCreateDeviceGray()
    guard let ctx = CGContext(
        data: &pixels,
        width: width,
        height: height,
        bitsPerComponent: 8,
        bytesPerRow: width,
        space: colorSpace,
        bitmapInfo: CGImageAlphaInfo.none.rawValue
    ) else {
        return ""
    }
    ctx.interpolationQuality = .medium
    ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: width, height: height))

    let hexChars: [Character] = Array("0123456789abcdef")
    var out = String()
    out.reserveCapacity(width * height * 2)
    for px in pixels {
        out.append(hexChars[Int(px >> 4)])
        out.append(hexChars[Int(px & 0x0F)])
    }
    return out
}

private typealias MRRegisterFn = @convention(c) (DispatchQueue) -> Void
private typealias MRGetInfoFn = @convention(c) (DispatchQueue, @escaping @convention(block) (CFDictionary?) -> Void) -> Void
private typealias MRGetPlayingFn = @convention(c) (DispatchQueue, @escaping @convention(block) (Bool) -> Void) -> Void

private final class NowPlayingMonitor: NSObject {
    private var mrHandle: UnsafeMutableRawPointer?
    private var mrRegister: MRRegisterFn?
    private var mrGetInfo: MRGetInfoFn?
    private var mrGetPlaying: MRGetPlayingFn?

    private var lastEmitted: TrackSnapshot?
    private var cachedArtKey: String = ""
    private var cachedArtHex: String = ""
    private var mrIsPlayingFlag: Bool = false

    func start() {
        loadMediaRemote()

        if let reg = mrRegister {
            reg(DispatchQueue.main)
            let nc = NotificationCenter.default
            for name in [
                "kMRMediaRemoteNowPlayingInfoDidChangeNotification",
                "kMRMediaRemoteNowPlayingApplicationIsPlayingDidChangeNotification",
                "kMRMediaRemoteNowPlayingApplicationDidChangeNotification",
            ] {
                nc.addObserver(
                    self,
                    selector: #selector(handleUpdateNotification(_:)),
                    name: NSNotification.Name(name),
                    object: nil
                )
            }
        }

        // Also listen for Music / Spotify distributed notifications for instant updates
        let dnc = DistributedNotificationCenter.default()
        for name in [
            "com.apple.Music.playerInfo",
            "com.spotify.client.PlaybackStateChanged",
        ] {
            dnc.addObserver(
                self,
                selector: #selector(handleUpdateNotification(_:)),
                name: NSNotification.Name(name),
                object: nil
            )
        }

        // Periodic sync every 2.5s for seek/position updates or player close
        let timer = Timer(timeInterval: 2.5, repeats: true) { [weak self] _ in
            self?.refresh()
        }
        RunLoop.main.add(timer, forMode: .common)

        refresh()
    }

    private func loadMediaRemote() {
        let path = "/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote"
        guard let handle = dlopen(path, RTLD_NOW) else { return }
        mrHandle = handle
        if let sym = dlsym(handle, "MRMediaRemoteRegisterForNowPlayingNotifications") {
            mrRegister = unsafeBitCast(sym, to: MRRegisterFn.self)
        }
        if let sym = dlsym(handle, "MRMediaRemoteGetNowPlayingInfo") {
            mrGetInfo = unsafeBitCast(sym, to: MRGetInfoFn.self)
        }
        if let sym = dlsym(handle, "MRMediaRemoteGetNowPlayingApplicationIsPlaying") {
            mrGetPlaying = unsafeBitCast(sym, to: MRGetPlayingFn.self)
        }
    }

    @objc private func handleUpdateNotification(_ note: Notification) {
        refresh()
    }

    private func refresh() {
        if let getPlaying = mrGetPlaying {
            getPlaying(DispatchQueue.main) { [weak self] isPlaying in
                self?.mrIsPlayingFlag = isPlaying
                self?.queryMediaRemoteInfo()
            }
        } else {
            queryMediaRemoteInfo()
        }
    }

    private func queryMediaRemoteInfo() {
        guard let getInfo = mrGetInfo else {
            emitIfChanged(.empty)
            return
        }
        getInfo(DispatchQueue.main) { [weak self] cfDict in
            guard let self = self else { return }
            guard let dict = cfDict as? [String: Any], !dict.isEmpty else {
                self.cachedArtKey = ""
                self.cachedArtHex = ""
                self.emitIfChanged(.empty)
                return
            }

            let title = (dict["kMRMediaRemoteNowPlayingInfoTitle"] as? String) ?? ""
            let artist = (dict["kMRMediaRemoteNowPlayingInfoArtist"] as? String)
                ?? (dict["kMRMediaRemoteNowPlayingInfoAlbum"] as? String)
                ?? ""
            if title.isEmpty && artist.isEmpty {
                self.cachedArtKey = ""
                self.cachedArtHex = ""
                self.emitIfChanged(.empty)
                return
            }

            let duration = (dict["kMRMediaRemoteNowPlayingInfoDuration"] as? NSNumber)?.doubleValue ?? 0.0
            let baseElapsed = (dict["kMRMediaRemoteNowPlayingInfoElapsedTime"] as? NSNumber)?.doubleValue ?? 0.0
            let rate = (dict["kMRMediaRemoteNowPlayingInfoPlaybackRate"] as? NSNumber)?.doubleValue
            let playing = rate.map { $0 > 0.01 } ?? self.mrIsPlayingFlag

            var elapsed = baseElapsed
            if playing, let ts = dict["kMRMediaRemoteNowPlayingInfoTimestamp"] as? Date {
                let dt = Date().timeIntervalSince(ts)
                if dt > 0.0 && dt < 36000.0 {
                    elapsed += dt * (rate ?? 1.0)
                }
            }
            if duration > 0.5 {
                elapsed = min(max(0.0, elapsed), duration)
            } else {
                elapsed = max(0.0, elapsed)
            }

            let key = "\(title)|\(artist)"
            var artHex = ""
            if self.cachedArtKey == key && !self.cachedArtHex.isEmpty {
                artHex = self.cachedArtHex
            } else if let artData = dict["kMRMediaRemoteNowPlayingInfoArtworkData"] as? Data, !artData.isEmpty {
                artHex = downsampleToLumaHex(imageData: artData)
                self.cachedArtKey = key
                self.cachedArtHex = artHex
            } else if self.cachedArtKey != key {
                self.cachedArtKey = key
                self.cachedArtHex = ""
            }

            self.emitIfChanged(TrackSnapshot(
                title: title,
                artist: artist,
                elapsed: elapsed,
                duration: max(0.0, duration),
                playing: playing,
                artHex: artHex
            ))
        }
    }

    private func emitIfChanged(_ snap: TrackSnapshot) {
        if let prev = lastEmitted {
            let sameMeta = prev.title == snap.title
                && prev.artist == snap.artist
                && prev.playing == snap.playing
                && prev.artHex == snap.artHex
                && abs(prev.duration - snap.duration) < 0.5
                && abs(prev.elapsed - snap.elapsed) < 1.5
            if sameMeta {
                return
            }
        }
        lastEmitted = snap

        let line = String(
            format: "{\"title\":\"%@\",\"artist\":\"%@\",\"elapsed\":%.2f,\"duration\":%.2f,\"playing\":%@,\"art\":\"%@\"}\n",
            jsonEscape(snap.title),
            jsonEscape(snap.artist),
            snap.elapsed,
            snap.duration,
            snap.playing ? "true" : "false",
            snap.artHex
        )
        if let data = line.data(using: .utf8) {
            FileHandle.standardOutput.write(data)
            fflush(stdout)
        }
    }
}

/// C entry point invoked via `/usr/bin/perl -MDynaLoader` so macOS 15.4+ grants MediaRemote access.
@_cdecl("taktlicht_nowplaying_run")
public func taktlicht_nowplaying_run(
    _ unused0: UnsafeMutableRawPointer?,
    _ unused1: UnsafeMutableRawPointer?
) {
    _ = unused0
    _ = unused1
    signal(SIGPIPE, SIG_DFL)
    let monitor = NowPlayingMonitor()
    monitor.start()
    RunLoop.main.run()
}
