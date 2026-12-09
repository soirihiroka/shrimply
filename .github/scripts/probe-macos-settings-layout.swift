import AppKit

@MainActor
final class SettingsActions: NSObject {
    var parent: NSWindow?
    var sheet: NSWindow?
    var resets = 0

    @objc func done(_ sender: NSButton) { parent?.endSheet(sheet!) }
    @objc func reset(_ sender: NSButton) { resets += 1 }
}

@main
struct SettingsSheetProbe {
    @MainActor
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        let size = NSSize(width: 760, height: 520)
        let parent = makeWindow(.editor, title: "Shrimply", size: NSSize(width: 900, height: 650), minimum: size)
        let sheet = makeWindow(.settings, title: "Shortcuts", size: size, minimum: size)
        let actions = SettingsActions()
        actions.parent = parent
        actions.sheet = sheet
        let done = NSButton(title: "Done", target: actions, action: #selector(SettingsActions.done(_:)))
        let reset = NSButton(title: "Reset All Shortcuts", target: actions, action: #selector(SettingsActions.reset(_:)))
        let navigation = NSScrollView()
        navigation.drawsBackground = false
        let navigationRows = NSStackView(views: ["All Shortcuts", "General", "Playback", "Timeline", "Preview"].map {
            NSTextField(labelWithString: $0)
        })
        navigationRows.orientation = .vertical
        navigationRows.alignment = .leading
        navigationRows.spacing = 12
        navigationRows.edgeInsets = NSEdgeInsets(top: 8, left: 12, bottom: 8, right: 12)
        navigationRows.frame.size = navigationRows.fittingSize
        navigation.documentView = navigationRows
        let search = NSSearchField()
        search.placeholderString = "Search shortcuts"
        let formPointer = createSettingsForm()
        let form = Unmanaged<NSView>.fromOpaque(formPointer).takeRetainedValue()
        let grouped: NSArray = [[["General"], ["New Project", "", "⌘N"], ["Open Project", "", "⌘O"]]]
        let list = NSScrollView()
        list.drawsBackground = false
        let listGroup: [Any] = [["Sources"], [list, [NSButton(), NSButton(), NSButton()] as [NSButton]]]
        let listed: NSArray = [listGroup]
        func showPage(_ id: NSString, sections: NSArray) {
            updateSettingsForm(
                formPointer, Unmanaged.passUnretained(id).toOpaque(),
                Unmanaged.passUnretained(sections).toOpaque(), -1, -1, 0
            )
        }
        showPage("grouped", sections: grouped)
        layoutSettings(
            Unmanaged.passUnretained(sheet).toOpaque(), Unmanaged.passUnretained(navigation).toOpaque(),
            formPointer, Unmanaged.passUnretained(search).toOpaque(),
            Unmanaged.passUnretained(done).toOpaque(), Unmanaged.passUnretained(reset).toOpaque()
        )
        let content = sheet.contentView!
        let footer = done.superview!.superview!
        func equal(_ a: CGFloat, _ b: CGFloat) -> Bool { abs(a - b) < 0.5 }
        func verifyAndCapture(_ page: String) {
            content.layoutSubtreeIfNeeded()
            precondition(!search.isHidden && search.frame.width > 180)
            precondition(equal(navigation.frame.maxX, form.frame.minX))
            precondition(equal(footer.frame.minX, form.frame.minX))
            precondition(equal(footer.frame.maxX, content.bounds.maxX))
            precondition(equal(footer.frame.minY, content.bounds.minY))
            precondition(equal(footer.frame.maxY, form.frame.minY))
            precondition(navigation.borderType == .noBorder)
            precondition(reset.frame.maxX <= done.frame.minX)
            precondition(sheet.defaultButtonCell === done.cell)
            if #available(macOS 26.0, *) { precondition(done.borderShape == .roundedRectangle) }
            precondition([NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton].allSatisfy {
                sheet.standardWindowButton($0)?.isHidden ?? true
            })
            let bitmap = content.bitmapImageRepForCachingDisplay(in: content.bounds)!
            content.cacheDisplay(in: content.bounds, to: bitmap)
            let pixelScale = CGFloat(bitmap.pixelsWide) / content.bounds.width
            let split = Int((form.frame.minX * pixelScale).rounded())
            for point in [130, 220, 320] {
                let y = Int(CGFloat(point) * pixelScale)
                let left = bitmap.colorAt(x: split - 2, y: y)!.usingColorSpace(.deviceRGB)!
                let right = bitmap.colorAt(x: split + 2, y: y)!.usingColorSpace(.deviceRGB)!
                precondition(abs(left.redComponent - right.redComponent) < 0.04
                    && abs(left.greenComponent - right.greenComponent) < 0.04
                    && abs(left.blueComponent - right.blueComponent) < 0.04
                    && abs(left.alphaComponent - right.alphaComponent) < 0.04,
                    "Unexpected join on \(page) at \(point): \(left) vs. \(right)")
            }
            let directory = URL(fileURLWithPath: CommandLine.arguments[1])
            try! bitmap.representation(using: .png, properties: [:])!.write(to: directory.appendingPathComponent("settings-\(page).png"))
            print("Verified \(page): sidebar and form touch, footer is flush, search is visible, traffic lights are absent.")
        }
        app.finishLaunching()
        parent.center()
        parent.makeKeyAndOrderFront(nil)
        app.activate()
        parent.beginSheet(sheet) { _ in
            precondition(actions.resets == 1)
            print("Reset action fired and Done dismissed the sheet.")
            exit(0)
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
            verifyAndCapture("grouped")
            let key = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command,
                timestamp: 0, windowNumber: sheet.windowNumber, context: nil, characters: "f",
                charactersIgnoringModifiers: "f", isARepeat: false, keyCode: 3)!
            precondition(content.performKeyEquivalent(with: key) && search.currentEditor() != nil)
            sheet.makeFirstResponder(nil)
            showPage("listed", sections: listed)
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) {
                verifyAndCapture("listed")
                reset.performClick(nil)
                done.performClick(nil)
            }
        }
        app.run()
    }
}
