import AppKit
import Metal
import QuartzCore
import ScreenSaver

/// Native macOS `ScreenSaverView` backed by `taktlicht-ffi` (`wgpu` over `CAMetalLayer`).
///
/// Key macOS 14+ invariants enforced here:
/// - Per-screen `NSView.displayLink(target:selector:)` paces cleanly to 60/120/144 Hz ProMotion without
///   contending with `wgpu`'s `CAMetalDrawable` swapchain.
/// - Destroys the GPU engine & layer on `stopAnimation()`, `com.apple.screensaver.willstop`, and
///   `viewDidMoveToWindow()` (`window == nil`) so stopped views never leak multi-GB swapchains.
/// - Subscribes to `AudioBridgeReceiver.shared` for live system audio while sandboxed.
@objc(TaktlichtSaverView)
final class TaktlichtSaverView: ScreenSaverView {
    private static let willStop = Notification.Name("com.apple.screensaver.willstop")

    private var metalLayer: CAMetalLayer?
    private var engine: OpaquePointer?
    private var displayLink: CADisplayLink?
    private var willStopObserver: NSObjectProtocol?
    private var configSheet: TaktlichtConfigSheet?
    private var lastFrameTime: CFTimeInterval = CACurrentMediaTime()

    // Live audio bridge inbox (populated on background UDP queue, drained on display-link tick)
    private let pcmLock = NSLock()
    private var pcmQueue: [Float] = []
    private var pcmChannels: UInt32 = 2
    private var pcmSampleRate: UInt32 = 48_000
    private var lastLiveAudioTime: CFTimeInterval = 0
    private var bridgeToken: UUID?

    private var audioMode: TaktlichtSettings.AudioMode = .liveWithDemoFallback

    override init?(frame: NSRect, isPreview: Bool) {
        super.init(frame: frame, isPreview: isPreview)
        commonInit()
    }

    required init?(coder: NSCoder) {
        super.init(coder: coder)
        commonInit()
    }

    deinit {
        releaseResources()
        if let willStopObserver {
            DistributedNotificationCenter.default().removeObserver(willStopObserver)
        }
    }

    private func commonInit() {
        if !isPreview {
            willStopObserver = DistributedNotificationCenter.default().addObserver(
                forName: Self.willStop,
                object: nil,
                queue: .main
            ) { [weak self] _ in
                self?.stopAnimation()
            }
        }
        installMetalLayer()
    }

    override var isOpaque: Bool { true }
    override var hasConfigureSheet: Bool { true }

    override var configureSheet: NSWindow? {
        let sheet = TaktlichtConfigSheet(
            onSaved: { [weak self] in self?.applySettings() },
            onClose: { [weak self] in
                guard let w = self?.configSheet?.window else { return }
                w.sheetParent?.endSheet(w)
            }
        )
        configSheet = sheet
        return sheet.window
    }

    private func installMetalLayer() {
        let layer = CAMetalLayer()
        layer.device = MTLCreateSystemDefaultDevice()
        layer.pixelFormat = .bgra8Unorm_srgb
        layer.isOpaque = true
        layer.backgroundColor = CGColor(gray: 0, alpha: 1)
        layer.contentsGravity = .resize
        self.metalLayer = layer
        self.layer = layer
        self.wantsLayer = true
    }

    private func ensureEngine() {
        guard engine == nil else { return }
        if metalLayer == nil {
            installMetalLayer()
        }
        guard let metalLayer else { return }
        let scale = Float(window?.backingScaleFactor ?? 2.0)
        let physW = UInt32(max(1.0, (bounds.width * CGFloat(scale)).rounded()))
        let physH = UInt32(max(1.0, (bounds.height * CGFloat(scale)).rounded()))
        metalLayer.contentsScale = CGFloat(scale)
        metalLayer.drawableSize = CGSize(width: CGFloat(physW), height: CGFloat(physH))

        let layerPtr = Unmanaged.passUnretained(metalLayer).toOpaque()
        engine = taktlicht_engine_create_metal(layerPtr, physW, physH, scale, Date().timeIntervalSince1970)
        applySettings()
    }

    private func applySettings() {
        guard let d = TaktlichtSettings.defaults() else { return }
        let vis = UInt32(max(0, d.integer(forKey: TaktlichtSettings.Key.visualizer)))
        let pal = UInt32(max(0, d.integer(forKey: TaktlichtSettings.Key.palette)))
        let disp = UInt32(max(0, d.integer(forKey: TaktlichtSettings.Key.display)))
        let groove = UInt32(max(0, d.integer(forKey: TaktlichtSettings.Key.groove)))
        let bands = UInt32(TaktlichtSettings.loadVuBands(from: d))
        let cycleMins = UInt32(TaktlichtSettings.loadAutoCycleMinutes(from: d))
        let cycleTrackChange = TaktlichtSettings.loadAutoCycleTrackChange(from: d)
        let cycleMask = TaktlichtSettings.loadCycleMask(from: d)
        let cyclePalettes = TaktlichtSettings.loadCyclePalettes(from: d)
        let paletteMask = TaktlichtSettings.loadPaletteCycleMask(from: d)
        let showNowPlaying = TaktlichtSettings.loadShowNowPlaying(from: d)
        audioMode = TaktlichtSettings.AudioMode(rawValue: d.integer(forKey: TaktlichtSettings.Key.audioMode))
            ?? .liveWithDemoFallback

        guard let engine else { return }
        taktlicht_engine_set_visualizer(engine, vis)
        taktlicht_engine_set_palette(engine, pal)
        taktlicht_engine_set_display(engine, disp)
        taktlicht_engine_set_groove(engine, groove)
        taktlicht_engine_set_vu_bands(engine, bands)
        taktlicht_engine_set_auto_cycle_minutes(engine, cycleMins)
        taktlicht_engine_set_auto_cycle_track_change(engine, cycleTrackChange)
        taktlicht_engine_set_cycle_mask(engine, cycleMask)
        taktlicht_engine_set_cycle_palettes(engine, cyclePalettes)
        taktlicht_engine_set_palette_cycle_mask(engine, paletteMask)
        taktlicht_engine_set_show_now_playing(engine, showNowPlaying)
        taktlicht_engine_set_demo_mode(engine, audioMode == .demoOnly)
    }

    private func updateDrawableSize() {
        guard let metalLayer else { return }
        let scale = Float(window?.backingScaleFactor ?? 2.0)
        let physW = UInt32(max(1.0, (bounds.width * CGFloat(scale)).rounded()))
        let physH = UInt32(max(1.0, (bounds.height * CGFloat(scale)).rounded()))
        metalLayer.contentsScale = CGFloat(scale)
        let newSize = CGSize(width: CGFloat(physW), height: CGFloat(physH))
        if metalLayer.drawableSize != newSize {
            metalLayer.drawableSize = newSize
        }
        if let engine {
            taktlicht_engine_resize(engine, physW, physH, scale)
        }
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        updateDrawableSize()
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        updateDrawableSize()
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil {
            stopAnimation()
            return
        }
        updateDrawableSize()
        if isAnimating {
            attachDisplayLink()
        }
    }

    override func startAnimation() {
        super.startAnimation()
        ensureEngine()
        updateDrawableSize()
        subscribeBridgeIfNeeded()
        lastFrameTime = CACurrentMediaTime()
        attachDisplayLink()
    }

    override func stopAnimation() {
        super.stopAnimation()
        releaseResources()
    }

    private func releaseResources() {
        detachDisplayLink()
        if let token = bridgeToken {
            AudioBridgeReceiver.shared.unsubscribe(token)
            bridgeToken = nil
        }
        if let eng = engine {
            taktlicht_engine_destroy(eng)
            engine = nil
        }
        if metalLayer != nil {
            metalLayer = nil
            let blank = CALayer()
            blank.backgroundColor = CGColor(gray: 0, alpha: 1)
            layer = blank
        }
    }

    private func subscribeBridgeIfNeeded() {
        guard bridgeToken == nil else { return }
        bridgeToken = AudioBridgeReceiver.shared.subscribe { [weak self] samples, ch, sr, arrival in
            guard let self else { return }
            self.pcmLock.lock()
            if self.pcmQueue.count > 16_384 {
                self.pcmQueue.removeFirst(self.pcmQueue.count - 8_192)
            }
            self.pcmQueue.append(contentsOf: samples)
            self.pcmChannels = ch
            self.pcmSampleRate = sr
            self.lastLiveAudioTime = arrival
            self.pcmLock.unlock()
        }
    }

    private func attachDisplayLink() {
        detachDisplayLink()
        guard window != nil else { return }
        let link = self.displayLink(target: self, selector: #selector(onDisplayLink(_:)))
        link.add(to: .main, forMode: .common)
        displayLink = link
        lastFrameTime = CACurrentMediaTime()
    }

    private func detachDisplayLink() {
        displayLink?.invalidate()
        displayLink = nil
    }

    @objc private func onDisplayLink(_ link: CADisplayLink) {
        guard let engine else { return }
        let now = CACurrentMediaTime()
        let dt = Float(min(0.05, max(0.0, now - lastFrameTime)))
        lastFrameTime = now

        // Drain live audio bridge samples if available
        var drained: [Float] = []
        var ch: UInt32 = 2
        var sr: UInt32 = 48_000
        var lastAudio: CFTimeInterval = 0
        pcmLock.lock()
        if !pcmQueue.isEmpty {
            drained = pcmQueue
            pcmQueue.removeAll(keepingCapacity: true)
        }
        ch = pcmChannels
        sr = pcmSampleRate
        lastAudio = lastLiveAudioTime
        pcmLock.unlock()

        let hasRecentBridge = (now - lastAudio) < 1.5
        let useDemo: Bool
        switch audioMode {
        case .demoOnly:
            useDemo = true
        case .liveOnly:
            useDemo = false
        case .liveWithDemoFallback:
            useDemo = !hasRecentBridge
        }
        taktlicht_engine_set_demo_mode(engine, useDemo)

        if !useDemo && !drained.isEmpty {
            drained.withUnsafeBufferPointer { ptr in
                if let base = ptr.baseAddress {
                    taktlicht_engine_push_pcm(engine, base, ptr.count, ch, sr)
                }
            }
        }

        let date = Date()
        let comps = Calendar.current.dateComponents([.hour, .minute], from: date)
        let hour = UInt8(max(0, min(23, comps.hour ?? 0)))
        let minute = UInt8(max(0, min(59, comps.minute ?? 0)))
        _ = taktlicht_engine_render_frame(engine, dt, date.timeIntervalSince1970, hour, minute)
    }
}
