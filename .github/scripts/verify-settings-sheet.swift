import AppKit

@MainActor
final class SheetActions: NSObject {
    let parent: NSWindow
    let sheet: NSWindow
    init(parent: NSWindow, sheet: NSWindow) {
        self.parent = parent
        self.sheet = sheet
    }
    @objc func done(_ sender: NSButton) {
        parent.endSheet(sheet)
    }
}

@main
struct SettingsSheetCheck {
    @MainActor
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        let size = NSSize(width: 760, height: 520)
        let parent = makeWindow(.editor, title: "Shrimply", size: NSSize(width: 900, height: 650), minimum: size)
        let sheet = makeWindow(.settings, title: "Keyboard Shortcuts", size: size, minimum: size)
        let actions = SheetActions(parent: parent, sheet: sheet)
        let done = NSButton(title: "Done", target: actions, action: #selector(SheetActions.done(_:)))
        let navigation = NSScrollView()
        let categories = NSStackView(views: ["All Shortcuts", "Editor", "Playback", "Timeline", "Preview"].map {
            NSTextField(labelWithString: $0)
        })
        categories.orientation = .vertical
        categories.alignment = .leading
        categories.spacing = 14
        categories.edgeInsets = NSEdgeInsets(top: 10, left: 24, bottom: 10, right: 10)
        categories.frame.size = categories.fittingSize
        navigation.drawsBackground = false
        navigation.documentView = categories
        let search = NSSearchField()
        search.placeholderString = "Search shortcuts"
        let form = createSettingsForm()
        let page: NSString = "shortcuts:all"
        let sections: NSArray = [[["Editor"], ["Export media", "", "⌘E"], ["Settings", "", "⌘,"]]]
        updateSettingsForm(form, Unmanaged.passUnretained(page).toOpaque(), Unmanaged.passUnretained(sections).toOpaque(), 0, 1)
        layoutSettings(
            Unmanaged.passUnretained(sheet).toOpaque(), Unmanaged.passUnretained(navigation).toOpaque(),
            form, Unmanaged.passUnretained(search).toOpaque(), Unmanaged.passUnretained(done).toOpaque()
        )
        Unmanaged<NSView>.fromOpaque(form).release()
        app.finishLaunching()
        parent.center()
        parent.makeKeyAndOrderFront(nil)
        app.activate()
        sheet.contentView!.layoutSubtreeIfNeeded()
        parent.beginSheet(sheet) { _ in
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                precondition(parent.attachedSheet == nil)
                print("Done dismissed the sheet and unblocked the editor.")
                exit(0)
            }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
            withExtendedLifetime(actions) {
                precondition(parent.attachedSheet === sheet && sheet.sheetParent === parent)
                precondition([NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton].allSatisfy {
                    sheet.standardWindowButton($0)?.isHidden ?? true
                })
                precondition(sheet.defaultButtonCell === done.cell)
                sheet.makeKey()
                sheet.makeFirstResponder(nil)
                sheet.enableKeyEquivalentForDefaultButtonCell()
                FileHandle.standardError.write(Data("Sheet is key: \(app.keyWindow === sheet)\n".utf8))
                let key = Array(done.keyEquivalent.utf8)
                FileHandle.standardError.write(Data("Done keyboard bytes \(key), bezel \(String(describing: done.bezelColor))\n".utf8))
                precondition(done.keyEquivalent == "\r" || key.isEmpty, "default keyboard bytes: \(key)")
                let content = sheet.contentView!
                content.layoutSubtreeIfNeeded()
                let summary = "Sheet content \(content.bounds), navigation \(navigation.frame), Done \(done.frame)"
                let rect = content.bounds
                let bitmap = content.bitmapImageRepForCachingDisplay(in: rect)!
                content.cacheDisplay(in: rect, to: bitmap)
                try! bitmap.representation(using: .png, properties: [:])!.write(
                    to: URL(fileURLWithPath: CommandLine.arguments[1])
                )
                precondition(abs(content.bounds.width - size.width) < 1, summary)
                precondition(abs(navigation.frame.width - content.bounds.width * 0.30) < 1, summary)
                precondition(search.frame.maxY > navigation.frame.maxY)
                precondition(search.frame.maxX < navigation.frame.maxX && search.superview === navigation.superview)
                precondition(done.frame.minY >= 0 && done.frame.maxY < 64, summary)
                precondition(abs(done.alignmentRect(forFrame: done.frame).maxX - (content.bounds.maxX - 20)) < 1, summary)
                print("Verified native sheet attachment, split sidebar and bottom-right Done. \(summary)")
                let keyDown = NSEvent.keyEvent(
                    with: .keyDown, location: .zero, modifierFlags: [],
                    timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: sheet.windowNumber,
                    context: nil, characters: "\r", charactersIgnoringModifiers: "\r", isARepeat: false, keyCode: 36
                )!
                app.sendEvent(keyDown)
                DispatchQueue.main.asyncAfter(deadline: .now() + 3) {
                    fatalError("Return did not dismiss the Settings sheet")
                }
            }
        }
        app.run()
    }
}
