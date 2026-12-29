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
        static let vuBands = "vuBands"
        /// Auto-cycle interval in minutes (`0` = off / never).
        static let autoCycleMinutes = "autoCycleMinutes"
        /// Cycle automatically when an inter-track silence gap is detected (overrides timer).
        static let autoCycleTrackChange = "autoCycleTrackChange"
        /// Legacy seconds key retained only for migrating older preferences.
        static let legacyAutoCycleSecs = "autoCycle"
        /// Bitmask of visualizers included when auto-cycling (bit `i` = catalog index `i`).
        static let cycleMask = "cycleMask"
        /// Also advance color scheme whenever auto-cycling visualizers.
        static let cyclePalettes = "cyclePalettes"
        /// Bitmask of color schemes included when palette cycling is enabled (bit `i` = palette index `i`).
        static let paletteCycleMask = "paletteCycleMask"
        /// Show the Horizon Baseline Strip when OS Now Playing metadata is available.
        static let showNowPlaying = "showNowPlaying"
    }

    enum AudioMode: Int {
        /// Uses live system audio from `taktlicht --audio-bridge`, falling back to Demo Groove when silent/offline.
        case liveWithDemoFallback = 0
        /// Uses live system audio from `taktlicht --audio-bridge`, staying pitch-black / clock-only when offline.
        case liveOnly = 1
        /// Always runs the built-in synthetic musical groove.
        case demoOnly = 2
    }

    static let maxAutoCycleMinutes = 1440

    private static var defaultsMap: [String: Any] {
        [
            Key.visualizer: 0,
            Key.palette: 0,
            Key.display: 0,
            Key.audioMode: AudioMode.liveWithDemoFallback.rawValue,
            Key.groove: 0,
            Key.vuBands: 24,
            Key.autoCycleMinutes: 0,
            Key.autoCycleTrackChange: false,
            Key.cycleMask: Int(taktlicht_visualizer_all_mask()),
            Key.cyclePalettes: false,
            Key.paletteCycleMask: Int(taktlicht_palette_all_mask()),
            Key.showNowPlaying: true,
        ]
    }

    static func defaults() -> ScreenSaverDefaults? {
        let id = Bundle(for: TaktlichtSaverView.self).bundleIdentifier ?? "dev.taktlicht.app.saver"
        let d = ScreenSaverDefaults(forModuleWithName: id)
        d?.register(defaults: defaultsMap)
        d?.synchronize()
        return d
    }

    static func loadAutoCycleMinutes(from d: ScreenSaverDefaults) -> Int {
        if d.object(forKey: Key.autoCycleMinutes) != nil {
            return max(0, min(maxAutoCycleMinutes, d.integer(forKey: Key.autoCycleMinutes)))
        }
        let legacySecs = d.integer(forKey: Key.legacyAutoCycleSecs)
        if legacySecs > 0 {
            return max(1, min(maxAutoCycleMinutes, (legacySecs + 59) / 60))
        }
        return 0
    }

    static func loadAutoCycleTrackChange(from d: ScreenSaverDefaults) -> Bool {
        d.bool(forKey: Key.autoCycleTrackChange)
    }

    static func loadCycleMask(from d: ScreenSaverDefaults) -> UInt32 {
        let all = taktlicht_visualizer_all_mask()
        guard d.object(forKey: Key.cycleMask) != nil else {
            return all
        }
        let raw = UInt32(truncatingIfNeeded: d.integer(forKey: Key.cycleMask)) & all
        return raw == 0 ? all : raw
    }

    static func loadCyclePalettes(from d: ScreenSaverDefaults) -> Bool {
        d.bool(forKey: Key.cyclePalettes)
    }

    static func loadPaletteCycleMask(from d: ScreenSaverDefaults) -> UInt32 {
        let all = taktlicht_palette_all_mask()
        guard d.object(forKey: Key.paletteCycleMask) != nil else {
            return all
        }
        let raw = UInt32(truncatingIfNeeded: d.integer(forKey: Key.paletteCycleMask)) & all
        return raw == 0 ? all : raw
    }

    static func loadShowNowPlaying(from d: ScreenSaverDefaults) -> Bool {
        if d.object(forKey: Key.showNowPlaying) == nil {
            return true
        }
        return d.bool(forKey: Key.showNowPlaying)
    }

    static func loadVuBands(from d: ScreenSaverDefaults) -> Int {
        let v = d.integer(forKey: Key.vuBands)
        return max(8, min(48, v == 0 ? 24 : v))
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

/// Top-aligned container view so `NSScrollView` starts at the first visualizer (#00) instead of the bottom.
private final class FlippedClipView: NSView {
    override var isFlipped: Bool { true }
}

/// Native macOS options sheet populated dynamically from the `taktlicht-ffi` catalog, exposing all options.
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

    private let bandsSlider = NSSlider(value: 24, minValue: 8, maxValue: 48, target: nil, action: nil)
    private let bandsValueLabel = NSTextField(labelWithString: "24 bands")

    private let cycleModePopup = NSPopUpButton(frame: .zero, pullsDown: false)
    private let cycleMinutesField = NSTextField(string: "5")
    private let cycleStepper = NSStepper()
    private let cycleSuffixLabel = NSTextField(labelWithString: "min")
    private let cycleHintLabel = NSTextField(labelWithString: "")

    private let cyclePalettesCheck = NSButton(checkboxWithTitle: "Also cycle color schemes", target: nil, action: nil)
    private let paletteCycleHeaderLabel = NSTextField(labelWithString: "Color Schemes to Cycle Through")
    private var paletteCheckboxes: [NSButton] = []

    private let cycleHeaderLabel = NSTextField(labelWithString: "Visualizers to Cycle Through")
    private var visCheckboxes: [NSButton] = []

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

        for popup in [visPopup, palPopup, dispPopup, audioPopup, groovePopup] {
            popup.widthAnchor.constraint(equalToConstant: 310).isActive = true
        }

        // #00 VU Bands row
        bandsSlider.target = self
        bandsSlider.action = #selector(bandsSliderChanged)
        bandsSlider.isContinuous = true
        bandsSlider.widthAnchor.constraint(equalToConstant: 235).isActive = true
        bandsValueLabel.font = NSFont.monospacedDigitSystemFont(ofSize: NSFont.systemFontSize, weight: .regular)
        bandsValueLabel.widthAnchor.constraint(equalToConstant: 68).isActive = true
        let bandsRow = NSStackView(views: [bandsSlider, bandsValueLabel])
        bandsRow.spacing = 8
        bandsRow.alignment = .centerY

        // Auto-Cycle mode (Off / Timer / Track Change)
        cycleModePopup.addItems(withTitles: ["Off", "Timer", "Track Change"])
        cycleModePopup.target = self
        cycleModePopup.action = #selector(cycleModeChanged)

        let intFmt = NumberFormatter()
        intFmt.numberStyle = .none
        intFmt.allowsFloats = false
        intFmt.minimum = 1
        intFmt.maximum = NSNumber(value: TaktlichtSettings.maxAutoCycleMinutes)
        cycleMinutesField.formatter = intFmt
        cycleMinutesField.alignment = .right
        cycleMinutesField.widthAnchor.constraint(equalToConstant: 54).isActive = true
        cycleMinutesField.target = self
        cycleMinutesField.action = #selector(cycleMinutesEdited)

        cycleStepper.minValue = 1
        cycleStepper.maxValue = Double(TaktlichtSettings.maxAutoCycleMinutes)
        cycleStepper.increment = 1
        cycleStepper.valueWraps = false
        cycleStepper.target = self
        cycleStepper.action = #selector(cycleStepperChanged)

        cycleHintLabel.textColor = .secondaryLabelColor
        cycleHintLabel.font = NSFont.systemFont(ofSize: NSFont.smallSystemFontSize)

        let cycleRow = NSStackView(views: [
            cycleModePopup,
            cycleMinutesField,
            cycleStepper,
            cycleSuffixLabel,
            cycleHintLabel,
        ])
        cycleRow.spacing = 6
        cycleRow.alignment = .centerY

        cyclePalettesCheck.target = self
        cyclePalettesCheck.action = #selector(cyclePalettesToggled)

        let grid = NSGridView(views: [
            [NSTextField(labelWithString: "Visualizer"), visPopup],
            [NSTextField(labelWithString: "Color Scheme"), palPopup],
            [NSTextField(labelWithString: "Display Mode"), dispPopup],
            [NSTextField(labelWithString: "Audio Source"), audioPopup],
            [NSTextField(labelWithString: "Demo Groove"), groovePopup],
            [NSTextField(labelWithString: "#00 VU Bands"), bandsRow],
            [NSTextField(labelWithString: "Auto-Cycle"), cycleRow],
            [NSTextField(labelWithString: "Cycle Colors"), cyclePalettesCheck],
        ])
        grid.rowSpacing = 8
        grid.columnSpacing = 12
        grid.column(at: 0).xPlacement = .trailing

        let divider = NSBox()
        divider.boxType = .separator

        // Palette cycle selection header + compact 3x3 grid
        paletteCycleHeaderLabel.font = NSFont.boldSystemFont(ofSize: NSFont.systemFontSize)
        let btnPalAll = makeQuickButton("All", action: #selector(selectAllPalettes))
        let btnPalCurrent = makeQuickButton("Current", action: #selector(selectCurrentPaletteOnly))
        let palHeaderSpacer = NSView()
        palHeaderSpacer.setContentHuggingPriority(.defaultLow, for: .horizontal)
        let paletteHeaderRow = NSStackView(views: [paletteCycleHeaderLabel, palHeaderSpacer, btnPalAll, btnPalCurrent])
        paletteHeaderRow.spacing = 6
        paletteHeaderRow.alignment = .centerY

        let palNames = TaktlichtSettings.paletteList()
        var palRows: [[NSView]] = []
        var curRow: [NSView] = []
        for (idx, title) in palNames.enumerated() {
            let cb = NSButton(checkboxWithTitle: title, target: self, action: #selector(paletteCheckboxToggled(_:)))
            cb.tag = idx
            cb.font = NSFont.systemFont(ofSize: NSFont.smallSystemFontSize)
            paletteCheckboxes.append(cb)
            curRow.append(cb)
            if curRow.count == 3 {
                palRows.append(curRow)
                curRow = []
            }
        }
        if !curRow.isEmpty {
            palRows.append(curRow)
        }
        let palGrid = NSGridView(views: palRows)
        palGrid.rowSpacing = 4
        palGrid.columnSpacing = 12

        let divider2 = NSBox()
        divider2.boxType = .separator

        // Cycle selection header + quick preset buttons
        cycleHeaderLabel.font = NSFont.boldSystemFont(ofSize: NSFont.systemFontSize)
        let btnAll = makeQuickButton("All", action: #selector(selectAllVisualizers))
        let btnClocks = makeQuickButton("Clocks", action: #selector(selectClockVisualizers))
        let btnAudio = makeQuickButton("Audio", action: #selector(selectAudioVisualizers))
        let btnCurrent = makeQuickButton("Current", action: #selector(selectCurrentOnly))
        let headerSpacer = NSView()
        headerSpacer.setContentHuggingPriority(.defaultLow, for: .horizontal)
        let cycleHeaderRow = NSStackView(views: [cycleHeaderLabel, headerSpacer, btnAll, btnClocks, btnAudio, btnCurrent])
        cycleHeaderRow.spacing = 6
        cycleHeaderRow.alignment = .centerY

        // Scrollable 25-visualizer checklist
        let names = TaktlichtSettings.visualizerList()
        let listStack = NSStackView()
        listStack.orientation = .vertical
        listStack.alignment = .leading
        listStack.spacing = 4
        listStack.edgeInsets = NSEdgeInsets(top: 8, left: 10, bottom: 8, right: 10)
        listStack.translatesAutoresizingMaskIntoConstraints = false

        for (idx, title) in names.enumerated() {
            let cb = NSButton(checkboxWithTitle: title, target: self, action: #selector(visualizerCheckboxToggled(_:)))
            cb.tag = idx
            cb.font = NSFont.systemFont(ofSize: NSFont.smallSystemFontSize)
            visCheckboxes.append(cb)
            listStack.addArrangedSubview(cb)
        }

        let docView = FlippedClipView()
        docView.translatesAutoresizingMaskIntoConstraints = false
        docView.addSubview(listStack)
        NSLayoutConstraint.activate([
            listStack.topAnchor.constraint(equalTo: docView.topAnchor),
            listStack.leadingAnchor.constraint(equalTo: docView.leadingAnchor),
            listStack.trailingAnchor.constraint(equalTo: docView.trailingAnchor),
            listStack.bottomAnchor.constraint(equalTo: docView.bottomAnchor),
        ])

        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = false
        scroll.borderType = .bezelBorder
        scroll.drawsBackground = true
        scroll.documentView = docView
        scroll.heightAnchor.constraint(equalToConstant: 145).isActive = true
        docView.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor).isActive = true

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

        let root = NSStackView(views: [grid, divider, paletteHeaderRow, palGrid, divider2, cycleHeaderRow, scroll, note, footer])
        root.orientation = .vertical
        root.alignment = .width
        root.spacing = 10
        root.edgeInsets = NSEdgeInsets(top: 18, left: 20, bottom: 18, right: 20)
        view = root
        view.frame.size = NSSize(width: 520, height: 560)
        reload()
    }

    private func makeQuickButton(_ title: String, action: Selector) -> NSButton {
        let btn = NSButton(title: title, target: self, action: action)
        btn.controlSize = .small
        btn.bezelStyle = .rounded
        return btn
    }

    func reload() {
        guard let d = TaktlichtSettings.defaults() else { return }
        visPopup.selectItem(at: max(0, min(visPopup.numberOfItems - 1, d.integer(forKey: TaktlichtSettings.Key.visualizer))))
        palPopup.selectItem(at: max(0, min(palPopup.numberOfItems - 1, d.integer(forKey: TaktlichtSettings.Key.palette))))
        dispPopup.selectItem(at: max(0, min(dispPopup.numberOfItems - 1, d.integer(forKey: TaktlichtSettings.Key.display))))
        audioPopup.selectItem(at: max(0, min(audioPopup.numberOfItems - 1, d.integer(forKey: TaktlichtSettings.Key.audioMode))))
        groovePopup.selectItem(at: max(0, min(groovePopup.numberOfItems - 1, d.integer(forKey: TaktlichtSettings.Key.groove))))

        let bands = TaktlichtSettings.loadVuBands(from: d)
        bandsSlider.integerValue = bands
        bandsValueLabel.stringValue = "\(bands) bands"

        let mins = TaktlichtSettings.loadAutoCycleMinutes(from: d)
        let trackChange = TaktlichtSettings.loadAutoCycleTrackChange(from: d)
        if trackChange {
            cycleModePopup.selectItem(at: 2)
        } else if mins > 0 {
            cycleModePopup.selectItem(at: 1)
        } else {
            cycleModePopup.selectItem(at: 0)
        }
        let displayMins = mins > 0 ? mins : 5
        cycleMinutesField.integerValue = displayMins
        cycleStepper.integerValue = displayMins
        syncCycleControlsEnabled()

        applyMaskToCheckboxes(TaktlichtSettings.loadCycleMask(from: d))

        cyclePalettesCheck.state = TaktlichtSettings.loadCyclePalettes(from: d) ? .on : .off
        applyPaletteMaskToCheckboxes(TaktlichtSettings.loadPaletteCycleMask(from: d))
        syncPaletteControlsEnabled()
    }

    private func syncPaletteControlsEnabled() {
        let enabled = cyclePalettesCheck.state == .on
        for cb in paletteCheckboxes {
            cb.isEnabled = enabled
        }
        paletteCycleHeaderLabel.textColor = enabled ? .labelColor : .tertiaryLabelColor
    }

    private func applyPaletteMaskToCheckboxes(_ mask: UInt32) {
        let effective = (mask & taktlicht_palette_all_mask()) == 0 ? taktlicht_palette_all_mask() : mask
        for cb in paletteCheckboxes {
            let bit: UInt32 = 1 << UInt32(cb.tag)
            cb.state = (effective & bit) != 0 ? .on : .off
        }
        updatePaletteCycleCountLabel()
    }

    private func currentPaletteMaskFromCheckboxes() -> UInt32 {
        var mask: UInt32 = 0
        for cb in paletteCheckboxes where cb.state == .on {
            mask |= (1 << UInt32(cb.tag))
        }
        return mask == 0 ? taktlicht_palette_all_mask() : mask
    }

    private func updatePaletteCycleCountLabel() {
        let count = paletteCheckboxes.filter { $0.state == .on }.count
        paletteCycleHeaderLabel.stringValue = "Color Schemes to Cycle Through (\(count) / \(paletteCheckboxes.count))"
    }

    private func syncCycleControlsEnabled() {
        let mode = cycleModePopup.indexOfSelectedItem
        let isTimer = mode == 1
        cycleMinutesField.isHidden = !isTimer
        cycleStepper.isHidden = !isTimer
        cycleSuffixLabel.isHidden = !isTimer
        cycleMinutesField.isEnabled = isTimer
        cycleStepper.isEnabled = isTimer
        if mode == 2 {
            cycleHintLabel.stringValue = "On inter-track silence gap"
            cycleHintLabel.isHidden = false
        } else if mode == 0 {
            cycleHintLabel.stringValue = "Never cycle"
            cycleHintLabel.isHidden = false
        } else {
            cycleHintLabel.isHidden = true
        }
    }

    private func applyMaskToCheckboxes(_ mask: UInt32) {
        let effective = (mask & taktlicht_visualizer_all_mask()) == 0 ? taktlicht_visualizer_all_mask() : mask
        for cb in visCheckboxes {
            let bit: UInt32 = 1 << UInt32(cb.tag)
            cb.state = (effective & bit) != 0 ? .on : .off
        }
        updateCycleCountLabel()
    }

    private func currentMaskFromCheckboxes() -> UInt32 {
        var mask: UInt32 = 0
        for cb in visCheckboxes where cb.state == .on {
            mask |= (1 << UInt32(cb.tag))
        }
        return mask == 0 ? taktlicht_visualizer_all_mask() : mask
    }

    private func updateCycleCountLabel() {
        let count = visCheckboxes.filter { $0.state == .on }.count
        cycleHeaderLabel.stringValue = "Visualizers to Cycle Through (\(count) / \(visCheckboxes.count))"
    }

    @objc private func bandsSliderChanged() {
        let bands = max(8, min(48, bandsSlider.integerValue))
        bandsSlider.integerValue = bands
        bandsValueLabel.stringValue = "\(bands) bands"
    }

    @objc private func cycleModeChanged() {
        syncCycleControlsEnabled()
    }

    @objc private func cycleStepperChanged() {
        let val = max(1, min(TaktlichtSettings.maxAutoCycleMinutes, cycleStepper.integerValue))
        cycleMinutesField.integerValue = val
    }

    @objc private func cycleMinutesEdited() {
        let val = max(1, min(TaktlichtSettings.maxAutoCycleMinutes, cycleMinutesField.integerValue))
        cycleMinutesField.integerValue = val
        cycleStepper.integerValue = val
    }

    @objc private func cyclePalettesToggled() {
        syncPaletteControlsEnabled()
    }

    @objc private func paletteCheckboxToggled(_ sender: NSButton) {
        let checkedCount = paletteCheckboxes.filter { $0.state == .on }.count
        if checkedCount == 0 {
            sender.state = .on
        }
        updatePaletteCycleCountLabel()
    }

    @objc private func selectAllPalettes() {
        applyPaletteMaskToCheckboxes(taktlicht_palette_all_mask())
    }

    @objc private func selectCurrentPaletteOnly() {
        let idx = UInt32(max(0, palPopup.indexOfSelectedItem))
        applyPaletteMaskToCheckboxes(1 << idx)
    }

    @objc private func visualizerCheckboxToggled(_ sender: NSButton) {
        // Keep at least one visualizer checked so cycling always has a valid target.
        let checkedCount = visCheckboxes.filter { $0.state == .on }.count
        if checkedCount == 0 {
            sender.state = .on
        }
        updateCycleCountLabel()
    }

    @objc private func selectAllVisualizers() {
        applyMaskToCheckboxes(taktlicht_visualizer_all_mask())
    }

    @objc private func selectClockVisualizers() {
        applyMaskToCheckboxes(taktlicht_visualizer_clocks_mask())
    }

    @objc private func selectAudioVisualizers() {
        applyMaskToCheckboxes(taktlicht_visualizer_audio_only_mask())
    }

    @objc private func selectCurrentOnly() {
        let idx = UInt32(max(0, visPopup.indexOfSelectedItem))
        applyMaskToCheckboxes(1 << idx)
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
        d.set(max(8, min(48, bandsSlider.integerValue)), forKey: TaktlichtSettings.Key.vuBands)

        let mode = cycleModePopup.indexOfSelectedItem
        let mins: Int
        let trackChange = mode == 2
        if mode == 1 {
            mins = max(1, min(TaktlichtSettings.maxAutoCycleMinutes, cycleMinutesField.integerValue))
        } else {
            mins = 0
        }
        d.set(mins, forKey: TaktlichtSettings.Key.autoCycleMinutes)
        d.set(trackChange, forKey: TaktlichtSettings.Key.autoCycleTrackChange)
        d.set(Int(currentMaskFromCheckboxes()), forKey: TaktlichtSettings.Key.cycleMask)
        d.set(cyclePalettesCheck.state == .on, forKey: TaktlichtSettings.Key.cyclePalettes)
        d.set(Int(currentPaletteMaskFromCheckboxes()), forKey: TaktlichtSettings.Key.paletteCycleMask)
        d.synchronize()
        onSaved()
        onClose()
    }

    @objc private func cancelTapped() {
        onClose()
    }
}
