import Darwin
import Foundation
import QuartzCore

/// Shared non-blocking loopback UDP receiver (`127.0.0.1:47620`) for `taktlicht --audio-bridge`.
///
/// One socket per extension process fans out incoming `TKLT` stereo `f32le` PCM packets to all
/// active `TaktlichtSaverView` displays (multi-monitor safe) and closes cleanly when idle.
final class AudioBridgeReceiver: @unchecked Sendable {
    static let shared = AudioBridgeReceiver()
    static let defaultPort: UInt16 = 47_620

    typealias Handler = (_ samples: [Float], _ channels: UInt32, _ sampleRate: UInt32, _ arrivalTime: CFTimeInterval) -> Void

    private let lock = NSLock()
    private var subscribers: [UUID: Handler] = [:]
    private var sockFD: Int32 = -1
    private var readSource: DispatchSourceRead?
    private let queue = DispatchQueue(label: "dev.taktlicht.saver.audio-bridge", qos: .userInteractive)

    private init() {}

    func subscribe(_ handler: @escaping Handler) -> UUID {
        let token = UUID()
        lock.lock()
        let shouldStart = subscribers.isEmpty
        subscribers[token] = handler
        lock.unlock()
        if shouldStart {
            queue.async { [weak self] in self?.startSocketIfNeeded() }
        }
        return token
    }

    func unsubscribe(_ token: UUID) {
        lock.lock()
        subscribers.removeValue(forKey: token)
        let shouldStop = subscribers.isEmpty
        lock.unlock()
        if shouldStop {
            queue.async { [weak self] in self?.stopSocketIfUnused() }
        }
    }

    private func startSocketIfNeeded() {
        guard sockFD < 0 else { return }

        let fd = Darwin.socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP)
        guard fd >= 0 else { return }

        var yes: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, socklen_t(MemoryLayout<Int32>.size))
        setsockopt(fd, SOL_SOCKET, SO_REUSEPORT, &yes, socklen_t(MemoryLayout<Int32>.size))
        _ = fcntl(fd, F_SETFL, O_NONBLOCK)

        var addr = sockaddr_in()
        addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = Self.defaultPort.bigEndian
        addr.sin_addr = in_addr(s_addr: inet_addr("127.0.0.1"))

        let bound = withUnsafePointer(to: &addr) { ptr -> Int32 in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                Darwin.bind(fd, sa, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        guard bound == 0 else {
            Darwin.close(fd)
            return
        }

        sockFD = fd
        let source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: queue)
        source.setEventHandler { [weak self] in self?.drainSocket() }
        source.setCancelHandler {
            Darwin.close(fd)
        }
        readSource = source
        source.resume()
    }

    private func stopSocketIfUnused() {
        lock.lock()
        let isEmpty = subscribers.isEmpty
        lock.unlock()
        guard isEmpty else { return }
        readSource?.cancel()
        readSource = nil
        sockFD = -1
    }

    private func drainSocket() {
        guard sockFD >= 0 else { return }
        var buf = [UInt8](repeating: 0, count: 4096)

        while true {
            let n = buf.withUnsafeMutableBytes { raw -> ssize_t in
                guard let base = raw.baseAddress else { return -1 }
                return Darwin.recv(sockFD, base, raw.count, 0)
            }
            if n <= 8 {
                break
            }
            // Verify 8-byte TKLT header: [b'T', b'K', b'L', b'T', ch_lo, ch_hi, sr10_lo, sr10_hi]
            if buf[0] != 0x54 || buf[1] != 0x4B || buf[2] != 0x4C || buf[3] != 0x54 {
                continue
            }
            let channels = UInt32(buf[4]) | (UInt32(buf[5]) << 8)
            let sampleRate = (UInt32(buf[6]) | (UInt32(buf[7]) << 8)) * 10
            let payloadBytes = n - 8
            if channels == 0 || sampleRate < 8_000 || payloadBytes <= 0 || (payloadBytes % 4) != 0 {
                continue
            }
            let floatCount = payloadBytes / 4
            var floats = [Float](repeating: 0, count: floatCount)
            for i in 0..<floatCount {
                let o = 8 + i * 4
                let bits = UInt32(buf[o])
                    | (UInt32(buf[o + 1]) << 8)
                    | (UInt32(buf[o + 2]) << 16)
                    | (UInt32(buf[o + 3]) << 24)
                floats[i] = Float(bitPattern: bits)
            }

            let now = CACurrentMediaTime()
            lock.lock()
            let currentHandlers = Array(subscribers.values)
            lock.unlock()
            for h in currentHandlers {
                h(floats, channels, sampleRate, now)
            }
        }
    }
}
