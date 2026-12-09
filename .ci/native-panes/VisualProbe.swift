import AppKit

@MainActor
final class FileRows: NSView {
    override var isFlipped: Bool { true }
}
@MainActor
final class LauncherProbe: NSObject {
    var refreshes = 0

    @objc func refreshLauncherProjects(_ sender: Any?) { refreshes += 1 }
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
            let list = Unmanaged<NSView>.fromOpaque(makeSettingsListRow(pointer(addressLabel), pointer(radio), true)).takeRetainedValue()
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
            list.layoutSubtreeIfNeeded()
            try capture(sheet, "settings-\(name)")
            let labelX = list.convert(addressLabel.alignmentRect(forFrame: addressLabel.frame), to: form).minX
            let buttonX = radio.convert(radio.bounds, to: form).minX
            print("Server row label x \(labelX), plain label x \(titleLabel.frame.minX), radio x \(buttonX)")
            precondition(abs(labelX - titleLabel.frame.minX) < 1, "Server text moved from its leading alignment: \(labelX)")
            precondition(buttonX > labelX + 300, "Server radio is not at the trailing edge")
            parent.endSheet(sheet)
            wait()
        }
        let info = makeWindow(.editor, title: "Project and Clip Info", size: NSSize(width: 440, height: 350), minimum: .zero)
        let infoRows = [["Tracks", "3 video tracks, 7 audio tracks, 0 caption tracks"], ["Duration", "122.07s"], ["Project File", "/Users/runner/Projects/Some very long filename for grouped metadata.shrimp", "Reveal in Finder"]] as NSArray
        let group = Unmanaged<NSView>.fromOpaque(makeInfoGroup(pointer(infoRows))).takeRetainedValue()
        let infoRoot = info.contentView!
        group.translatesAutoresizingMaskIntoConstraints = false
        infoRoot.addSubview(group)
        NSLayoutConstraint.activate([
            group.leadingAnchor.constraint(equalTo: infoRoot.leadingAnchor, constant: 18),
            group.trailingAnchor.constraint(equalTo: infoRoot.trailingAnchor, constant: -18),
            group.topAnchor.constraint(equalTo: infoRoot.topAnchor, constant: 18)
        ])
        info.center()
        info.makeKeyAndOrderFront(nil)
        wait()
        log("Info group frame \(group.frame) fit \(group.fittingSize)")
        try capture(info, "grouped-info")
        precondition(group.frame.height >= 125)
        for width in [280.0, 600.0] {
            info.setContentSize(NSSize(width: width, height: 350))
            wait()
            log("Info group at \(width) frame \(group.frame)")
            try capture(info, "grouped-info-\(Int(width))")
        }
        let files = makeWindow(.editor, title: "Files", size: NSSize(width: 420, height: 460), minimum: .zero)
        let scroll = NSScrollView()
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = false
        scroll.scrollerStyle = .legacy
        let rows = FileRows(frame: NSRect(x: 0, y: 0, width: 420, height: 900))
        rows.autoresizingMask = [.width]
        for n in 0..<27 {
            let row = NSTextField(labelWithString: "♪  Media file \(n).opus")
            row.frame = NSRect(x: 16, y: 6 + 32 * n, width: 370, height: 28)
            rows.addSubview(row)
        }
        scroll.documentView = rows
        let field = NSSearchField()
        field.placeholderString = "Search files"
        let add = NSButton(image: NSImage(systemSymbolName: "plus", accessibilityDescription: "Add to Media Bin")!, target: nil, action: nil)
        add.widthAnchor.constraint(equalToConstant: 28).isActive = true
        add.heightAnchor.constraint(equalToConstant: 28).isActive = true
        let pane = Unmanaged<NSView>.fromOpaque(makeSearchPane(pointer(scroll), pointer(field), pointer(add))).takeRetainedValue()
        files.contentView = pane
        files.center()
        files.makeKeyAndOrderFront(nil)
        wait()
        pane.layoutSubtreeIfNeeded()
        let clip = scroll.contentView
        let scroller = scroll.verticalScroller!
        let header = field.convert(field.bounds, to: pane)
        let track = scroller.convert(scroller.bounds, to: pane)
        try capture(files, "files-initial")
        log("Files header \(header), track \(track), viewport \(scroll.documentVisibleRect), insets \(scroll.contentInsets)")
        var node: NSView? = field
        while let view = node {
            log("\(type(of: view)) frame \(view.frame) fitting \(view.fittingSize)")
            node = view.superview
        }
        precondition(header.height > 20 && header.width > 250)
        precondition(track.maxY <= header.minY + 1, "Scroll track overlaps the header")
        func go(_ y: Double) {
            var requested = clip.bounds
            requested.origin.y = y
            clip.scroll(to: clip.constrainBoundsRect(requested).origin)
            scroll.reflectScrolledClipView(clip)
            wait()
        }
        go(-rows.bounds.height)
        log("Top endpoint \(scroll.documentVisibleRect), scroller value \(scroller.doubleValue)")
        precondition(scroller.doubleValue < 0.01)
        try capture(files, "files-top")
        go(180)
        precondition(scroller.doubleValue > 0 && scroller.doubleValue < 1)
        try capture(files, "files-scrolled")
        go(rows.bounds.height)
        log("Bottom endpoint \(scroll.documentVisibleRect), scroller value \(scroller.doubleValue)")
        precondition(scroller.doubleValue > 0.99)
        precondition(abs(scroll.documentVisibleRect.maxY - rows.bounds.maxY) <= 1, "The range must finish after the final file")

        let launcher = LauncherProbe()
        installLauncherMainMenu(pointer(launcher))
        let menu = app.mainMenu!
        precondition(menu.items.map(\.title) == ["Shrimply", "File", "Edit", "Window"])
        let refresh = menu.items[1].submenu!.item(withTitle: "Refresh Projects")!
        precondition(refresh.keyEquivalent == "r")
        precondition(app.sendAction(refresh.action!, to: refresh.target, from: refresh))
        precondition(launcher.refreshes == 1)
        let projectScroll = Unmanaged<NSScrollView>.fromOpaque(makeLauncherProjectScroll(pointer(launcher), 420, 250)).takeRetainedValue()
        precondition(projectScroll.autohidesScrollers)
        precondition(projectScroll.scrollerStyle == NSScroller.preferredScrollerStyle)
        projectScroll.documentView = FileRows(frame: NSRect(x: 0, y: 0, width: 420, height: 900))
        files.contentView = projectScroll
        projectScroll.layoutSubtreeIfNeeded()
        func wheel(_ delta: Int32, _ phase: Int64) {
            let raw = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0)!
            raw.setIntegerValueField(.scrollWheelEventScrollPhase, value: phase)
            let event = NSEvent(cgEvent: raw)!
            log("Launcher wheel \(event.phase.rawValue), \(event.scrollingDeltaY), precise \(event.hasPreciseScrollingDeltas)")
            projectScroll.scrollWheel(with: event)
        }
        wheel(25, 1)
        wheel(30, 2)
        wheel(30, 2)
        wheel(0, 4)
        log("Launcher refresh actions \(launcher.refreshes)")
    }

    static func log(_ message: String) { FileHandle.standardError.write(Data((message + "\n").utf8)) }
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
