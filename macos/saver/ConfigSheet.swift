import AppKit
import ScreenSaver

/// Shared settings backed by `ScreenSaverDefaults` for both the saver view and its options sheet.
enum TaktlichtSettings {
    enum Key {
        static let visualizer = "visualizer"
        static let palette = "palette"
        static let display = "display"
        static let audioMode = "audioMode"
        static let groove = "groove"
        static let autoCycle = "autoCycle"
    }

    enum AudioMode: Int {
        /// Uses live system audio from `taktlicht --audio-bridge`, falling back to Demo Groove when silent/offline.
        case liveWithDemoFallback = 0
        /// Uses live system audio from `taktlicht --audio-bridge`, staying pitch-black / clock-only when offline.
        case liveOnly = 1
        /// Always runs the built-in synthetic musical groove.
        case demoOnly = 2
    }

    static let autoCycleValues: [Int] = [0, 30, 60, 120, 300]
    static let autoCycleLabels: [String] = ["Off", "Every 30 seconds", "Every 1 minute", "Every 2 minutes", "Every 5 minutes"]

    private static let defaultsMap: [String: Any] = [
        Key.visualizer: 0,
        Key.palette: 0,
        Key.display: 0,
        Key.audioMode: AudioMode.liveWithDemoFallback.rawValue,
        Key.groove: 0,
        Key.autoCycle: 0,
    ]

    static func defaults() -> ScreenSaverDefaults? {
        let id = Bundle(for: TaktlichtSaverView.self).bundleIdentifier ?? "dev.taktlicht.app.saver"
        let d = ScreenSaverDefaults(forModuleWithName: id)
        d?.register(defaults: defaultsMap)
        d?.synchronize()
        return d
    }

    static func visualizerList() -> [String] {
        (0..<taktlicht_visualizer_count()).compactMap { idx in
            taktlicht_visualizer_name(idx).map { String(cString: $0) }
        }
    }

    static func paletteList() -> [String] {
        (0..<taktlicht_palette_count()).compactMap { idx in
            taktlicht_palette_name(idx).map { String(cString: $0) }
        }
    }

    static func displayList() -> [String] {
        (0..<taktlicht_display_count()).compactMap { idx in
            taktlicht_display_name(idx).map { String(cString: $0) }
        }
    }

    static func grooveList() -> [String] {
        (0..<taktlicht_groove_count()).compactMap { idx in
            taktlicht_groove_name(idx).map { String(cString: $0) }
        }
    }
}

/// Native macOS options sheet populated dynamically from the `taktlicht-ffi` catalog.
final class TaktlichtConfigSheet: NSObject {
    private(set) var view = NSView()
    private(set) lazy var window: NSWindow = {
        let w = NSWindow(
            contentRect: NSRect(origin: .zero, size: view.frame.size),
            styleMask: [.titled],
            backing: .buffered,
            defer: false
        )
        w.contentView = view
        return w
    }()

    private let visPopup = NSPopUpButton(frame: .zero, pullsDown: false)
    private let palPopup = NSPopUpButton(frame: .zero, pullsDown: false)
    private let dispPopup = NSPopUpButton(frame: .zero, pullsDown: false)
    private let audioPopup = NSPopUpButton(frame: .zero, pullsDown: false)
    private let groovePopup = NSPopUpButton(frame: .zero, pullsDown: false)
    private let cyclePopup = NSPopUpButton(frame: .zero, pullsDown: false)

    private let onSaved: () -> Void
    private let onClose: () -> Void

    init(onSaved: @escaping () -> Void, onClose: @escaping () -> Void) {
        self.onSaved = onSaved
        self.onClose = onClose
        super.init()

        visPopup.addItems(withTitles: TaktlichtSettings.visualizerList())
        palPopup.addItems(withTitles: TaktlichtSettings.paletteList())
        dispPopup.addItems(withTitles: TaktlichtSettings.displayList())
        audioPopup.addItems(withTitles: [
            "Live Audio Bridge (Demo Fallback)",
            "Live Audio Bridge (Clock / Silence)",
            "Demo Groove Only",
        ])
        groovePopup.addItems(withTitles: TaktlichtSettings.grooveList())
        cyclePopup.addItems(withTitles: TaktlichtSettings.autoCycleLabels)

        for popup in [visPopup, palPopup, dispPopup, audioPopup, groovePopup, cyclePopup] {
            popup.widthAnchor.constraint(equalToConstant: 260).isActive = true
        }

        let grid = NSGridView(views: [
            [NSTextField(labelWithString: "Visualizer"), visPopup],
            [NSTextField(labelWithString: "Color Scheme"), palPopup],
            [NSTextField(labelWithString: "Display Mode"), dispPopup],
            [NSTextField(labelWithString: "Audio Source"), audioPopup],
            [NSTextField(labelWithString: "Demo Groove"), groovePopup],
            [NSTextField(labelWithString: "Auto-Cycle"), cyclePopup],
        ])
        grid.rowSpacing = 10
        grid.columnSpacing = 12
        grid.column(at: 0).xPlacement = .trailing

        let note = NSTextField(wrappingLabelWithString: "For live system audio while locked, run Taktlicht's audio bridge (scripts/install-macos-saver.sh --with-audio-bridge).")
        note.font = NSFont.systemFont(ofSize: NSFont.smallSystemFontSize)
        note.textColor = .secondaryLabelColor

        let ok = NSButton(title: "OK", target: self, action: #selector(save))
        ok.keyEquivalent = "\r"
        let cancel = NSButton(title: "Cancel", target: self, action: #selector(cancelTapped))
        cancel.keyEquivalent = "\u{1b}"
        let spacer = NSView()
        spacer.setContentHuggingPriority(.defaultLow, for: .horizontal)
        let footer = NSStackView(views: [spacer, cancel, ok])
        footer.spacing = 8
        footer.alignment = .centerY

        let root = NSStackView(views: [grid, note, footer])
        root.orientation = .vertical
        root.alignment = .width
        root.spacing = 14
        root.edgeInsets = NSEdgeInsets(top: 20, left: 20, bottom: 20, right: 20)
        view = root
        view.frame.size = NSSize(width: 420, height: 295)
        reload()
    }

    func reload() {
        guard let d = TaktlichtSettings.defaults() else { return }
        visPopup.selectItem(at: max(0, min(visPopup.numberOfItems - 1, d.integer(forKey: TaktlichtSettings.Key.visualizer))))
        palPopup.selectItem(at: max(0, min(palPopup.numberOfItems - 1, d.integer(forKey: TaktlichtSettings.Key.palette))))
        dispPopup.selectItem(at: max(0, min(dispPopup.numberOfItems - 1, d.integer(forKey: TaktlichtSettings.Key.display))))
        audioPopup.selectItem(at: max(0, min(audioPopup.numberOfItems - 1, d.integer(forKey: TaktlichtSettings.Key.audioMode))))
        groovePopup.selectItem(at: max(0, min(groovePopup.numberOfItems - 1, d.integer(forKey: TaktlichtSettings.Key.groove))))
        let savedSecs = d.integer(forKey: TaktlichtSettings.Key.autoCycle)
        let cycleIdx = TaktlichtSettings.autoCycleValues.firstIndex(of: savedSecs) ?? 0
        cyclePopup.selectItem(at: cycleIdx)
    }

    @objc private func save() {
        guard let d = TaktlichtSettings.defaults() else {
            onClose()
            return
        }
        d.set(max(0, visPopup.indexOfSelectedItem), forKey: TaktlichtSettings.Key.visualizer)
        d.set(max(0, palPopup.indexOfSelectedItem), forKey: TaktlichtSettings.Key.palette)
        d.set(max(0, dispPopup.indexOfSelectedItem), forKey: TaktlichtSettings.Key.display)
        d.set(max(0, audioPopup.indexOfSelectedItem), forKey: TaktlichtSettings.Key.audioMode)
        d.set(max(0, groovePopup.indexOfSelectedItem), forKey: TaktlichtSettings.Key.groove)
        let cIdx = max(0, min(TaktlichtSettings.autoCycleValues.count - 1, cyclePopup.indexOfSelectedItem))
        d.set(TaktlichtSettings.autoCycleValues[cIdx], forKey: TaktlichtSettings.Key.autoCycle)
        d.synchronize()
        onSaved()
        onClose()
    }

    @objc private func cancelTapped() {
        onClose()
    }
}
