import AppKit

@MainActor
final class FileRows: NSView {
    override var isFlipped: Bool { true }
}
@MainActor
final class LauncherProbe: NSObject {
    var refreshes = 0
    var mediaQueries: [String] = []

    @objc func filterMedia(_ field: NSSearchField) { mediaQueries.append(field.stringValue) }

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
            let nav = FileRows(frame: NSRect(x: 0, y: 0, width: 180, height: 54))
            let first = NSTextField(labelWithString: "Settings")
            first.frame = NSRect(x: 14, y: 4, width: 120, height: 20)
            let second = NSTextField(labelWithString: "Info")
            second.frame = NSRect(x: 14, y: 30, width: 120, height: 20)
            nav.addSubview(first)
            nav.addSubview(second)
            navigation.documentView = nav
            let search = NSSearchField()
            search.placeholderString = "Search settings"
            let form = NSView()
            let rate = NSPopUpButton(frame: NSRect(x: 132, y: 348, width: 330, height: 26))
            rate.addItems(withTitles: ["24", "25", "30", "60"])
            rate.selectItem(withTitle: "30")
            let fps = NSTextField(labelWithString: "FPS")
            fps.frame = NSRect(x: 16, y: 351, width: 116, height: 22)
            let resolution = NSTextField(labelWithString: "Resolution")
            resolution.frame = NSRect(x: 16, y: 315, width: 116, height: 22)
            let width = NSTextField(string: "1920")
            width.frame = NSRect(x: 132, y: 314, width: 162, height: 24)
            let height = NSTextField(string: "1080")
            height.frame = NSRect(x: 300, y: 314, width: 162, height: 24)
            for view in [fps as NSView, rate, resolution, width, height] { form.addSubview(view) }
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
            let searchBottom = search.convert(search.bounds, to: root).minY
            let firstTop = first.convert(first.bounds, to: root).maxY
            log("Settings search-to-first-row gap \(searchBottom - firstTop)")
            precondition(searchBottom - firstTop < 12)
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
        let segments = NSSegmentedControl(labels: ["Effect", "Inspect"], trackingMode: .selectOne, target: nil, action: nil)
        segments.segmentStyle = .rounded
        segments.segmentDistribution = .fillEqually
        segments.selectedSegment = 0
        segments.frame = NSRect(x: 18, y: 38, width: info.contentView!.bounds.width - 36, height: 28)
        info.contentView!.addSubview(segments)
        segments.selectedSegment = 1
        precondition(segments.isSelected(forSegment: 1) && !segments.isSelected(forSegment: 0))
        try capture(info, "native-segments")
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
        field.tag = 1
        let pane = SearchPane(scroll: scroll, search: field, add: add)
        files.contentView = pane
        files.center()
        files.makeKeyAndOrderFront(nil)
        wait()
        pane.layoutSubtreeIfNeeded()
        let clip = scroll.contentView
        let scroller = scroll.verticalScroller!
        let fieldFrame = field.convert(field.bounds, to: pane)
        let headerBottom = pane.bounds.height - scroll.contentInsets.top
        precondition(scroll.contentInsets.top == 36, "28-point glass capsule plus eight points above it")
        precondition(pane.bounds.height - fieldFrame.maxY >= 8, "the field stays inside the padded header")
        let track = scroller.convert(scroller.bounds, to: pane)
        try capture(files, "files-initial")
        log("Files search \(fieldFrame), track \(track), viewport \(scroll.documentVisibleRect), insets \(scroll.contentInsets)")
        var node: NSView? = field
        while let view = node {
            log("\(type(of: view)) frame \(view.frame) fitting \(view.fittingSize)")
            node = view.superview
        }
        precondition(fieldFrame.height >= 15 && fieldFrame.width > 250)
        precondition(track.maxY <= headerBottom + 1, "Scroll track overlaps the header")
        log("Glass display state: app active \(NSApp.isActive), Files window key \(files.isKeyWindow), Reduce Transparency \(NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency)")
        func go(_ y: Double) {
            var requested = clip.bounds
            requested.origin.y = y
            clip.scroll(to: clip.constrainBoundsRect(requested).origin)
            scroll.reflectScrolledClipView(clip)
            wait()
        }
        precondition(files.makeFirstResponder(field))
        let editor = field.currentEditor() as! NSTextView
        editor.insertText("opus", replacementRange: editor.selectedRange())
        precondition(editor.string == "opus")
        try capture(files, "files-typing")
        files.makeFirstResponder(nil)
        field.stringValue = ""
        go(-rows.bounds.height)
        log("Top endpoint \(scroll.documentVisibleRect), scroller value \(scroller.doubleValue)")
        precondition(scroller.doubleValue < 0.01)
        try capture(files, "files-top")
        go(180)
        precondition(scroller.doubleValue > 0 && scroller.doubleValue < 1)
        try capture(files, "files-scrolled")
        for (index, row) in rows.subviews.enumerated() {
            row.wantsLayer = true
            row.layer?.backgroundColor = (index.isMultiple(of: 2) ? NSColor.systemCyan : .systemOrange).cgColor
        }
        wait()
        try capture(files, "glass-backdrop-colors")
        for row in rows.subviews { row.layer?.backgroundColor = nil }

        go(rows.bounds.height)
        log("Bottom endpoint \(scroll.documentVisibleRect), scroller value \(scroller.doubleValue)")
        precondition(scroller.doubleValue > 0.99)
        precondition(abs(scroll.documentVisibleRect.maxY - rows.bounds.maxY) <= 1, "The range must finish after the final file")

        let mediaScroll = NSScrollView()
        let mediaRows = FileRows(frame: NSRect(x: 0, y: 0, width: 400, height: 650))
        for index in 0..<10 {
            let row = NSTextField(labelWithString: ["Music.opus", "Clip.mp4", "Cover.png"][index % 3])
            row.frame = NSRect(x: 16, y: 6 + 28 * index, width: 250, height: 20)
            mediaRows.addSubview(row)
        }
        mediaScroll.documentView = mediaRows
        let mediaSearch = NSSearchField()
        mediaSearch.placeholderString = "Find media"
        mediaSearch.sendsSearchStringImmediately = true
        let mediaProbe = LauncherProbe()
        mediaSearch.target = mediaProbe
        mediaSearch.action = #selector(LauncherProbe.filterMedia(_:))
        let mediaAdd = NSButton(image: NSImage(systemSymbolName: "plus", accessibilityDescription: "Add")!, target: nil, action: nil)
        mediaAdd.widthAnchor.constraint(equalToConstant: 28).isActive = true
        mediaAdd.heightAnchor.constraint(equalToConstant: 28).isActive = true
        let mediaPane = Unmanaged<NSView>.fromOpaque(makeMediaPane(pointer(mediaScroll), pointer(mediaSearch), pointer(mediaAdd))).takeRetainedValue()
        let existingToolbar = NSToolbar(identifier: "Editor toolbar")
        files.toolbar = existingToolbar
        existingToolbar.insertItem(withItemIdentifier: .flexibleSpace, at: 0)
        let existingItems = existingToolbar.items.map(\.itemIdentifier)
        files.contentView = mediaPane
        wait()
        try capture(files, "files-two-buttons")
        func button(_ view: NSView, tooltip: String) -> NSButton? {
            if let button = view as? NSButton, button.toolTip == tooltip { return button }
            return view.subviews.lazy.compactMap { button($0, tooltip: tooltip) }.first
        }
        let searchButton = button(mediaPane, tooltip: "Find media")!
        if #available(macOS 26.0, *) {
            precondition(searchButton.bezelStyle == .glass && mediaAdd.bezelStyle == .glass)
        }
        precondition(mediaSearch.window == nil || mediaSearch.isHiddenOrHasHiddenAncestor)
        precondition(!searchButton.isHidden && !mediaAdd.isHidden)
        let collapsedSize = searchButton.frame.size
        precondition(abs(mediaAdd.frame.minX - searchButton.frame.maxX - 6) < 0.5)
        searchButton.performClick(nil)
        wait()
        precondition(!mediaSearch.isHiddenOrHasHiddenAncestor)
        precondition(!searchButton.isHidden && searchButton.state == .on)
        precondition(mediaSearch.isBezeled && mediaSearch.bezelStyle == .roundedBezel)
        precondition(files.toolbar === existingToolbar && existingToolbar.items.map(\.itemIdentifier) == existingItems)
        precondition(mediaScroll.window === files)
        let mediaEditor = mediaSearch.currentEditor() as! NSTextView
        mediaEditor.insertText("opus", replacementRange: mediaEditor.selectedRange())
        precondition(mediaEditor.string == "opus")
        try capture(files, "files-expanded-search")
        searchButton.performClick(nil)
        wait()
        precondition(mediaSearch.window == nil || mediaSearch.isHiddenOrHasHiddenAncestor)
        precondition(searchButton.window === files && searchButton.frame.size == collapsedSize)
        precondition(mediaSearch.stringValue.isEmpty && mediaProbe.mediaQueries.last == "")
        searchButton.performClick(nil)
        wait()
        precondition(mediaSearch.window === files && mediaSearch.currentEditor() != nil)
        files.toolbar = nil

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
        let projects = FileRows(frame: NSRect(x: 0, y: 0, width: 420, height: 900))
        for index in 0..<22 {
            let title = NSTextField(labelWithString: ["Minecraft", "Untitled Project", "My Video"][index % 3])
            title.frame = NSRect(x: 16, y: 8 + 38 * index, width: 320, height: 24)
            projects.addSubview(title)
        }
        projectScroll.documentView = projects
        let projectSearch = NSSearchField()
        projectSearch.placeholderString = "Search Projects"
        files.contentView = SearchPane(scroll: projectScroll, search: projectSearch)
        files.contentView!.layoutSubtreeIfNeeded()
        wait()
        try capture(files, "launcher-top")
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
        precondition(launcher.refreshes == 2)
        var projectBounds = projectScroll.contentView.bounds
        projectBounds.origin.y = 183
        projectScroll.contentView.scroll(to: projectBounds.origin)
        projectScroll.reflectScrolledClipView(projectScroll.contentView)
        wait()
        try capture(files, "launcher-scrolled")
        FileManager.default.createFile(atPath: CommandLine.arguments[1] + "/verified", contents: Data())
    }

    static func log(_ message: String) { FileHandle.standardError.write(Data((message + "\n").utf8)) }
    static func pointer(_ object: AnyObject) -> UnsafeRawPointer { UnsafeRawPointer(Unmanaged.passUnretained(object).toOpaque()) }
    static func wait() { RunLoop.current.run(until: .now.addingTimeInterval(0.5)) }
    static func capture(_ window: NSWindow, _ name: String) throws {
        if CommandLine.arguments.count > 2 {
            let directory = URL(fileURLWithPath: CommandLine.arguments[1])
            let request = directory.appendingPathComponent("capture-request")
            let acknowledgment = directory.appendingPathComponent("captured-\(name)")
            try "\(window.windowNumber) \(name)\n".write(to: request, atomically: true, encoding: .utf8)
            let deadline = Date().addingTimeInterval(10)
            while !FileManager.default.fileExists(atPath: acknowledgment.path) && Date() < deadline {
                RunLoop.current.run(until: Date().addingTimeInterval(0.04))
            }
            precondition(FileManager.default.fileExists(atPath: acknowledgment.path), "Capture request timed out")
            return
        }
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        process.arguments = ["-x", "-o", "-l\(window.windowNumber)", "\(CommandLine.arguments[1])/\(name).png"]
        try process.run()
        process.waitUntilExit()
        precondition(process.terminationStatus == 0)
    }
}
