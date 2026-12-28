import CoreAudio
import Foundation
import os

// Taktlicht macOS 14.2+ Global System Audio Core Audio Process Tap Helper.
//
// Emits a single JSON metadata line to stderr:
//   {"sample_rate": 48000, "channels": 2, "format": "f32le"}
// Then streams aligned raw interleaved 32-bit float little-endian PCM to stdout.

func fail(_ msg: String) -> Never {
    fputs("ERROR: \(msg)\n", stderr)
    exit(1)
}

/// Writes `count` bytes to `fd`, retrying on `EINTR` and partial writes so float32 PCM
/// frames never slip out of 4-byte alignment on pipe writes.
func writeAll(fd: Int32, data: UnsafeRawPointer, count: Int) -> Bool {
    var offset = 0
    while offset < count {
        let written = Darwin.write(fd, data.advanced(by: offset), count - offset)
        if written > 0 {
            offset += written
        } else if written < 0 && errno == EINTR {
            continue
        } else {
            return false
        }
    }
    return true
}

func readTapFormat(_ tapID: AudioObjectID) -> AudioStreamBasicDescription? {
    var asbd = AudioStreamBasicDescription()
    var asbdSize = UInt32(MemoryLayout<AudioStreamBasicDescription>.size)
    var fmtAddr = AudioObjectPropertyAddress(
        mSelector: kAudioTapPropertyFormat,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain
    )
    let status = AudioObjectGetPropertyData(tapID, &fmtAddr, 0, nil, &asbdSize, &asbd)
    return status == noErr ? asbd : nil
}

if CommandLine.arguments.contains("--help") || CommandLine.arguments.contains("-h") {
    fputs("Usage: taktlicht_tap\nStreams macOS global system audio as raw stereo f32le PCM to stdout.\n", stderr)
    exit(0)
}

// Global system-wide stereo mixdown tap (excluding nothing)
let tapDesc = CATapDescription(stereoGlobalTapButExcludeProcesses: [])
tapDesc.isPrivate = true
tapDesc.muteBehavior = .unmuted

var tapID: AudioObjectID = kAudioObjectUnknown
var status = AudioHardwareCreateProcessTap(tapDesc, &tapID)
guard status == noErr else {
    fail("AudioHardwareCreateProcessTap failed with OSStatus \(status). Grant System Audio Recording permission in System Settings -> Privacy & Security -> Screen & System Audio Recording.")
}

guard let asbd = readTapFormat(tapID) else {
    AudioHardwareDestroyProcessTap(tapID)
    fail("Failed to read tap audio stream format.")
}

let sampleRate = Int(asbd.mSampleRate.rounded())
let channels = Int(asbd.mChannelsPerFrame)
let isNonInterleaved = (asbd.mFormatFlags & kAudioFormatFlagIsNonInterleaved) != 0

let aggDesc: [String: Any] = [
    kAudioAggregateDeviceNameKey: "TaktlichtTapAggregate",
    kAudioAggregateDeviceUIDKey: UUID().uuidString,
    kAudioAggregateDeviceIsPrivateKey: true,
    kAudioAggregateDeviceTapAutoStartKey: true,
    kAudioAggregateDeviceTapListKey: [
        [
            kAudioSubTapUIDKey: tapDesc.uuid.uuidString,
            kAudioSubTapDriftCompensationKey: true,
        ]
    ],
]

var aggDeviceID: AudioObjectID = kAudioObjectUnknown
status = AudioHardwareCreateAggregateDevice(aggDesc as CFDictionary, &aggDeviceID)
guard status == noErr else {
    AudioHardwareDestroyProcessTap(tapID)
    fail("AudioHardwareCreateAggregateDevice failed with OSStatus \(status)")
}

signal(SIGPIPE, SIG_IGN)

let stopRequested = OSAllocatedUnfairLock(initialState: false)
func requestStop() {
    stopRequested.withLock { $0 = true }
    DispatchQueue.main.async { CFRunLoopStop(CFRunLoopGetMain()) }
}

let sigintSrc = DispatchSource.makeSignalSource(signal: SIGINT, queue: .main)
sigintSrc.setEventHandler { requestStop() }
sigintSrc.resume()
signal(SIGINT, SIG_IGN)

let sigtermSrc = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
sigtermSrc.setEventHandler { requestStop() }
sigtermSrc.resume()
signal(SIGTERM, SIG_IGN)

let stdoutFD = FileHandle.standardOutput.fileDescriptor
let ioQueue = DispatchQueue(label: "taktlicht.tap.io")

var ioProcID: AudioDeviceIOProcID?
status = AudioDeviceCreateIOProcIDWithBlock(&ioProcID, aggDeviceID, ioQueue) { _, inInputData, _, _, _ in
    let stopped = stopRequested.withLock { $0 }
    guard !stopped else { return }

    let abl = UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: inInputData))
    guard abl.count > 0 else { return }

    if !isNonInterleaved || abl.count == 1 {
        let buf = abl[0]
        if let data = buf.mData, buf.mDataByteSize > 0 {
            if !writeAll(fd: stdoutFD, data: data, count: Int(buf.mDataByteSize)) {
                requestStop()
            }
        }
    } else {
        let chCount = abl.count
        let frames = Int(abl[0].mDataByteSize) / MemoryLayout<Float>.size
        guard frames > 0 else { return }
        var interleaved = [Float](repeating: 0, count: frames * chCount)
        for ch in 0..<chCount {
            guard let ptr = abl[ch].mData?.assumingMemoryBound(to: Float.self) else { continue }
            for f in 0..<frames {
                interleaved[f * chCount + ch] = ptr[f]
            }
        }
        let byteCount = interleaved.count * MemoryLayout<Float>.size
        let ok = interleaved.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return true }
            return writeAll(fd: stdoutFD, data: base, count: byteCount)
        }
        if !ok {
            requestStop()
        }
    }
}

guard status == noErr, let procID = ioProcID else {
    AudioHardwareDestroyAggregateDevice(aggDeviceID)
    AudioHardwareDestroyProcessTap(tapID)
    fail("AudioDeviceCreateIOProcIDWithBlock failed with OSStatus \(status)")
}

status = AudioDeviceStart(aggDeviceID, procID)
guard status == noErr else {
    AudioDeviceDestroyIOProcID(aggDeviceID, procID)
    AudioHardwareDestroyAggregateDevice(aggDeviceID)
    AudioHardwareDestroyProcessTap(tapID)
    fail("AudioDeviceStart failed with OSStatus \(status)")
}

fputs("{\"sample_rate\": \(sampleRate), \"channels\": \(channels), \"format\": \"f32le\"}\n", stderr)
fflush(stderr)

CFRunLoopRun()

AudioDeviceStop(aggDeviceID, procID)
AudioDeviceDestroyIOProcID(aggDeviceID, procID)
AudioHardwareDestroyAggregateDevice(aggDeviceID)
AudioHardwareDestroyProcessTap(tapID)
