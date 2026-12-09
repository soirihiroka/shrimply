import AppKit

@MainActor
final class FadeView: NSView {
    override func draw(_ dirtyRect: NSRect) {
        let color = NSColor.windowBackgroundColor
        NSGradient(starting: color.withAlphaComponent(0), ending: color.withAlphaComponent(1))!.draw(in: bounds, angle: 90)
    }
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

@main
struct Main {
    static func main() throws {
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        app.finishLaunching()
        let parent = makeWindow(.editor, title: "Editor", size: NSSize(width: 980, height: 650), minimum: .zero)
        parent.center()
        parent.makeKeyAndOrderFront(nil)
        app.activate()
        for (name, appearance) in [("light", NSAppearance.Name.aqua), ("dark", .darkAqua)] {
            let sheet = makeWindow(.settings, title: "Project Settings", size: NSSize(width: 720, height: 460), minimum: .zero)
            sheet.appearance = NSAppearance(named: appearance)
            let navigation = NSScrollView()
            navigation.drawsBackground = false
            let title = NSTextField(labelWithString: "Settings\n\nInfo")
            title.frame = NSRect(x: 16, y: 290, width: 120, height: 58)
            let nav = NSView(frame: NSRect(x: 0, y: 0, width: 180, height: 360))
            nav.addSubview(title)
            navigation.documentView = nav
            let search = NSSearchField()
            search.placeholderString = "Search settings"
            let form = NSView()
            let formLabel = NSTextField(labelWithString: "FPS      30\n\nResolution      1920 × 1080")
            formLabel.frame = NSRect(x: 16, y: 300, width: 380, height: 64)
            form.addSubview(formLabel)
            let titleLabel = NSTextField(labelWithString: "Inference server")
            let addressLabel = NSTextField(labelWithString: "https://compute.example")
            let radio = NSButton(radioButtonWithTitle: "", target: nil, action: nil)
            radio.state = .on
            radio.setContentHuggingPriority(.required, for: .horizontal)
            radio.setContentCompressionResistancePriority(.required, for: .horizontal)
            let list = NSStackView(views: [addressLabel, radio])
            list.orientation = .horizontal
            list.spacing = 6
            list.frame = NSRect(x: 16, y: 206, width: 440, height: 24)
            titleLabel.frame = NSRect(x: 16, y: 242, width: 380, height: 24)
            form.addSubview(titleLabel)
            form.addSubview(list)
            let done = NSButton(title: "Done", target: nil, action: nil)
            layoutSettings(pointer(sheet), pointer(navigation), pointer(form), pointer(search), pointer(done), nil)
            parent.beginSheet(sheet)
            wait()
            precondition(sheet.standardWindowButton(.closeButton)?.isHidden ?? true)
            let root = sheet.contentView!
            let bitmap = root.bitmapImageRepForCachingDisplay(in: root.bounds)!
            root.cacheDisplay(in: root.bounds, to: bitmap)
            let sidebar = bitmap.colorAt(x: bitmap.pixelsWide / 6, y: bitmap.pixelsHigh / 2)!.usingColorSpace(.sRGB)!
            let body = bitmap.colorAt(x: bitmap.pixelsWide * 3 / 5, y: bitmap.pixelsHigh / 2)!.usingColorSpace(.sRGB)!
            precondition(abs(sidebar.redComponent - body.redComponent) >= 0.04, "Sidebar and content are too close: \(sidebar) \(body)")
            precondition(abs(addressLabel.convert(addressLabel.bounds, to: form).minX - titleLabel.frame.minX) < 1)
            precondition(radio.convert(radio.bounds, to: form).minX > addressLabel.convert(addressLabel.bounds, to: form).maxX)
            try capture(sheet, "settings-\(name)")
            parent.endSheet(sheet)
            wait()
        }
        let files = makeWindow(.editor, title: "Files", size: NSSize(width: 420, height: 460), minimum: .zero)
        let pane = files.contentView!
        let scroll = NSScrollView(frame: pane.bounds)
        scroll.autoresizingMask = [.width, .height]
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        let rows = NSView(frame: NSRect(x: 0, y: 0, width: 420, height: 900))
        for n in 0..<26 {
            let row = NSTextField(labelWithString: "♪  Media file \(n).opus")
            row.frame = NSRect(x: 16, y: 815 - 31 * n, width: 388, height: 26)
            rows.addSubview(row)
        }
        scroll.documentView = rows
        pane.addSubview(scroll)
        let fade = FadeView(frame: NSRect(x: 0, y: pane.bounds.height - 44, width: pane.bounds.width, height: 44))
        fade.autoresizingMask = [.width, .minYMargin]
        pane.addSubview(fade)
        let field = NSSearchField(frame: NSRect(x: 6, y: 0, width: 358, height: 28))
        field.placeholderString = "Search files"
        field.drawsBackground = false
        field.autoresizingMask = [.width, .height]
        let wrapper = NSView(frame: NSRect(x: 0, y: 0, width: 368, height: 28))
        wrapper.addSubview(field)
        let searchFrame = NSRect(x: 8, y: pane.bounds.height - 34, width: 368, height: 28)
        if #available(macOS 26.0, *) {
            let glass = NSGlassEffectView(frame: searchFrame)
            glass.cornerRadius = 14
            glass.contentView = wrapper
            pane.addSubview(glass)
        } else {
            let glass = NSVisualEffectView(frame: searchFrame)
            glass.blendingMode = .withinWindow
            glass.material = .popover
            glass.wantsLayer = true
            glass.layer?.cornerRadius = 14
            glass.layer?.masksToBounds = true
            glass.addSubview(wrapper)
            pane.addSubview(glass)
        }
        let add = NSButton(image: NSImage(systemSymbolName: "plus", accessibilityDescription: "Add to Media Bin")!, target: nil, action: nil)
        add.frame = NSRect(x: 384, y: pane.bounds.height - 34, width: 28, height: 28)
        if #available(macOS 26.0, *) { add.bezelStyle = .glass }
        pane.addSubview(add)
        files.center()
        files.makeKeyAndOrderFront(nil)
        wait()
        try capture(files, "files-top")
        scroll.contentView.scroll(to: NSPoint(x: 0, y: 375))
        scroll.reflectScrolledClipView(scroll.contentView)
        wait()
        try capture(files, "files-scrolled")
    }

    static func pointer(_ object: AnyObject) -> UnsafeRawPointer { UnsafeRawPointer(Unmanaged.passUnretained(object).toOpaque()) }
    static func wait() { RunLoop.current.run(until: .now.addingTimeInterval(0.5)) }
    static func capture(_ window: NSWindow, _ name: String) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        process.arguments = ["-x", "-o", "-l\(window.windowNumber)", "\(CommandLine.arguments[1])/\(name).png"]
        try process.run()
        process.waitUntilExit()
        precondition(process.terminationStatus == 0)
    }
}
