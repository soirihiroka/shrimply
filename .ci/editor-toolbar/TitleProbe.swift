import AppKit

@MainActor
final class ToolbarProbe: NSObject, NSToolbarDelegate, NSTextFieldDelegate {
    let panes = ["inspector", "timeline", "scopes"]
    let titleIdentifier = NSToolbarItem.Identifier("project-title")
    let row = NSStackView()
    let name = NSView()
    let label = NSButton(title: "Minecraft", target: nil, action: nil)
    let field = NSTextField(frame: .zero)
    let settings = NSButton(image: NSImage(systemSymbolName: "slider.horizontal.3", accessibilityDescription: "Project Settings")!, target: nil, action: nil)
    let leading = NSView()
    let error = NSButton(image: NSImage(systemSymbolName: "exclamationmark.circle", accessibilityDescription: "Save failed")!, target: nil, action: nil)
    let spinner = NSProgressIndicator()
    var committed = [String]()
    var openedSettings = false

    override init() {
        super.init()
        label.isBordered = false
        label.alignment = .center
        label.lineBreakMode = .byTruncatingTail
        label.target = self
        label.action = #selector(edit(_:))
        field.alignment = .center
        field.font = label.font
        field.usesSingleLineMode = true
        field.cell!.isScrollable = true
        field.setContentHuggingPriority(.fittingSizeCompression, for: .horizontal)
        field.setContentCompressionResistancePriority(.fittingSizeCompression, for: .horizontal)
        field.isHidden = true
        field.delegate = self
        settings.isBordered = false
        settings.target = self
        settings.action = #selector(openSettings(_:))
        error.isBordered = false
        error.isHidden = true
        spinner.style = .spinning
        spinner.controlSize = .small
        spinner.isDisplayedWhenStopped = false
        spinner.sizeToFit()
        for view in [settings, error, spinner] as [NSView] {
            let size = view === spinner ? spinner.frame.size.width : 28
            view.widthAnchor.constraint(equalToConstant: size).isActive = true
            view.heightAnchor.constraint(equalToConstant: size).isActive = true
        }
        row.orientation = .horizontal
        row.alignment = .centerY
        row.spacing = 4
        row.distribution = .fill
        for (parent, control) in [(leading, spinner), (leading, error), (name, label), (name, field)] as [(NSView, NSView)] {
            control.translatesAutoresizingMaskIntoConstraints = false
            parent.addSubview(control)
            control.centerXAnchor.constraint(equalTo: parent.centerXAnchor).isActive = true
            control.centerYAnchor.constraint(equalTo: parent.centerYAnchor).isActive = true
        }
        for control in [label, field] as [NSView] {
            control.widthAnchor.constraint(equalTo: name.widthAnchor).isActive = true
        }
        for control in [leading, name, settings] as [NSView] { row.addArrangedSubview(control) }
        for parent in [leading, name] {
            parent.heightAnchor.constraint(equalTo: settings.heightAnchor).isActive = true
        }
        name.widthAnchor.constraint(greaterThanOrEqualToConstant: 80).isActive = true
        name.widthAnchor.constraint(lessThanOrEqualToConstant: 240).isActive = true
        leading.widthAnchor.constraint(equalTo: settings.widthAnchor).isActive = true
    }

    var identifiers: [NSToolbarItem.Identifier] {
        panes.map(NSToolbarItem.Identifier.init(rawValue:))
            + [.flexibleSpace, titleIdentifier, .flexibleSpace, .init("export"), .init("project-options")]
    }

    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] { [] }
    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] { identifiers }

    func toolbar(_ toolbar: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier, willBeInsertedIntoToolbar: Bool) -> NSToolbarItem? {
        if id == titleIdentifier {
            let item = NSToolbarItem(itemIdentifier: id)
            item.view = row
            item.isBordered = false
            item.visibilityPriority = .high
            item.label = "Project"
            return item
        }
        let symbols = ["inspector": "sidebar.left", "timeline": "rectangle.bottomthird.inset.filled", "scopes": "sidebar.right", "export": "square.and.arrow.up", "project-options": "ellipsis.circle"]
        guard let symbol = symbols[id.rawValue] else { return nil }
        let item: NSToolbarItem
        if id.rawValue == "project-options" {
            let menu = NSMenuToolbarItem(itemIdentifier: id)
            menu.menu = NSMenu()
            menu.menu.addItem(withTitle: "Open", action: nil, keyEquivalent: "")
            menu.showsIndicator = true
            item = menu
        } else {
            item = NSToolbarItem(itemIdentifier: id)
            item.target = self
            item.action = #selector(openSettings(_:))
        }
        item.isBordered = true
        item.label = id.rawValue
        item.image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)
        return item
    }

    @objc func edit(_ sender: NSButton) {
        field.stringValue = label.title
        label.isHidden = true
        field.isHidden = false
        field.selectText(nil)
    }

    @objc func openSettings(_ sender: Any?) { openedSettings = true }

    func controlTextDidEndEditing(_ notification: Notification) { finish(commit: true) }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        guard selector == #selector(NSResponder.cancelOperation(_:)) else { return false }
        finish(commit: false)
        return true
    }

    func finish(commit: Bool) {
        guard !field.isHidden else { return }
        let value = field.stringValue
        field.isHidden = true
        if !commit { field.abortEditing() }
        label.isHidden = false
        if commit {
            committed.append(value)
            label.title = value
            label.invalidateIntrinsicContentSize()
        }
    }
}

@main
struct Main {
    static func main() throws {
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        app.finishLaunching()
        let probe = ToolbarProbe()
        let window = makeWindow(.editor, title: "Toolbar Probe", size: NSSize(width: 960, height: 280), minimum: NSSize(width: 360, height: 100))
        installToolbar(Unmanaged.passUnretained(window).toOpaque(), WindowRole.editor.rawValue,
                       Unmanaged.passUnretained(probe).toOpaque())
        window.center()
        window.makeKeyAndOrderFront(nil)
        app.activate()
        wait()
        let toolbar = window.toolbar!
        for (index, identifier) in probe.identifiers.enumerated() {
            toolbar.insertItem(withItemIdentifier: identifier, at: index)
        }
        wait()

        func frame(_ view: NSView) -> NSRect { view.convert(view.bounds, to: nil) }
        func close(_ a: Double, _ b: Double, _ reason: String) {
            precondition(abs(a - b) <= 1, "\(reason): \(a) vs \(b)")
        }
        func dumpTree(_ view: NSView, level: Int = 0) {
            guard level < 13 else { return }
            let name = String(describing: type(of: view))
            if name.contains("Toolbar") || name.contains("Glass") || view === probe.row || view === probe.field {
                print(String(repeating: " ", count: level), name, frame(view))
            }
            for child in view.subviews { dumpTree(child, level: level + 1) }
        }
        let titleItem = toolbar.items.first { $0.itemIdentifier == probe.titleIdentifier }!
        let idle = frame(probe.row)
        let idleName = frame(probe.name)
        print("Idle row \(idle), name \(idleName), settings \(frame(probe.settings)), label \(frame(probe.label))")
        dumpTree(window.contentView!.superview!)
        try capture(window, "idle")
        precondition(titleItem.isVisible && !titleItem.isBordered)
        precondition(toolbar.items.filter { probe.panes.contains($0.itemIdentifier.rawValue) }.count == 3)
        close(idle.midX, window.frame.width / 2, "title horizontal center")
        close(frame(probe.label).midY, frame(probe.settings).midY, "label and settings vertical center")
        close(idle.midY, window.standardWindowButton(.closeButton)!.convert(window.standardWindowButton(.closeButton)!.bounds, to: nil).midY, "title and traffic lights vertical center")
        probe.label.performClick(nil)
        wait()
        let editor = probe.field.currentEditor() as! NSTextView
        precondition(window.firstResponder === editor)
        precondition(editor.selectedRanges.first?.rangeValue == NSRange(location: 0, length: 9))
        for part in ["A new project name ", String(repeating: "long title ", count: 12)] {
            editor.insertText(part, replacementRange: NSRange(location: NSNotFound, length: 0))
            wait()
            close(frame(probe.row).width, idle.width, "typing preserves toolbar width")
            close(frame(probe.row).midX, idle.midX, "typing preserves toolbar position")
            close(frame(probe.field).midY, frame(probe.settings).midY, "field and settings vertical center")
            close(probe.field.alignmentRect(forFrame: probe.field.frame).width, idleName.width, "editor fits the title slot")
        }
        try capture(window, "editing")
        let manager = editor.layoutManager!
        manager.ensureLayout(for: editor.textContainer!)
        var lines = 0
        manager.enumerateLineFragments(forGlyphRange: NSRange(location: 0, length: manager.numberOfGlyphs)) { _, _, _, _, _ in lines += 1 }
        precondition(lines == 1, "Field editor wrapped to \(lines) lines")
        editor.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        wait()
        precondition(probe.committed.isEmpty && probe.label.title == "Minecraft")
        precondition(probe.field.isHidden && probe.field.currentEditor() == nil && window.firstResponder !== editor)
        probe.label.performClick(nil)
        let secondEditor = probe.field.currentEditor() as! NSTextView
        secondEditor.insertText("Harvest Valley", replacementRange: NSRange(location: NSNotFound, length: 0))
        secondEditor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        wait()
        precondition(probe.committed == ["Harvest Valley"] && probe.field.isHidden)
        probe.settings.performClick(nil)
        precondition(probe.openedSettings)
        for width in [480.0, 360.0] {
            window.setContentSize(NSSize(width: width, height: 280))
            wait()
            print("At \(width), visible \(toolbar.visibleItems!.map { $0.itemIdentifier.rawValue }) and title \(frame(probe.row))")
            try capture(window, "width-\(Int(width))")
            precondition(titleItem.isVisible)
        }
        print("Toolbar geometry, typing, Return, Escape and Project Settings action passed")
    }

    static func wait() { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.2)) }

    static func capture(_ window: NSWindow, _ name: String) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        process.arguments = ["-x", "-o", "-l\(window.windowNumber)", "\(CommandLine.arguments[1])/\(name).png"]
        try process.run()
        process.waitUntilExit()
        precondition(process.terminationStatus == 0)
    }
}
