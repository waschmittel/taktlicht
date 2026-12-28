import AppKit
import ScreenSaver

/// App-extension (`.appex`) entrypoints wired from `macos/saver/Info.plist`.

@objc(TaktlichtExtension)
final class TaktlichtExtension: ScreenSaverExtension {
    @objc override init() {
        super.init()
    }
}

@objc(TaktlichtViewController)
final class TaktlichtViewController: ScreenSaverViewController {
    override func loadView() {
        let v = TaktlichtSaverView(frame: .zero, isPreview: false)
        v?.autoresizingMask = [.width, .height]
        view = v ?? NSView()
    }
}

@objc(TaktlichtConfigViewController)
final class TaktlichtConfigViewController: ScreenSaverConfigurationViewController {
    private var sheet: TaktlichtConfigSheet?

    override func loadView() {
        let sheet = TaktlichtConfigSheet(
            onSaved: {},
            onClose: { [weak self] in self?.configureSheetDidEnd() }
        )
        self.sheet = sheet
        view = sheet.view
        preferredContentSize = sheet.view.frame.size
    }

    override func configureSheetWillPresent() {
        super.configureSheetWillPresent()
        sheet?.reload()
    }
}
