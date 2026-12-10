import AppKit

@MainActor
final class MediaFixture: NSView {
    let audio: Bool
    init(audio: Bool) {
        self.audio = audio
        super.init(frame: .zero)
    }
    required init?(coder: NSCoder) { fatalError() }

    override func draw(_ dirtyRect: NSRect) {
        if !audio {
            NSColor(srgbRed: 0.14, green: 0.22, blue: 0.29, alpha: 1).setFill()
            bounds.fill()
            return
        }
        let count = Int(bounds.width) / 4
        let center = bounds.midY
        let playhead = bounds.width * 0.27
        for index in 0..<count {
            let x = (CGFloat(index) + 0.5) * bounds.width / CGFloat(count)
            let height = (0.18 + 0.72 * abs(sin(CGFloat(index) * 0.19) * sin(CGFloat(index) * 0.43))) * (center - 3)
            let color = x <= playhead ? NSColor.controlAccentColor : NSColor.labelColor.withAlphaComponent(0.5)
            color.setFill()
            NSRect(x: x - 1, y: center - height, width: 2, height: height * 2).fill()
        }
        NSColor.controlAccentColor.setFill()
        NSRect(x: playhead, y: 0, width: 1, height: bounds.height).fill()
    }
}

@main @MainActor
struct InspectLayout {
    static func main() throws {
        NSApplication.shared.finishLaunching()
        let sizes: [(CGFloat, CGFloat)] = [(320, 235), (580, 320), (580, 475)]
        for (width, height) in sizes {
            for audio in [false, true] { try check(width: width, height: height, audio: audio) }
        }
        try settings()
    }

    static func check(width: CGFloat, height: CGFloat, audio: Bool) throws {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: width, height: height), styleMask: [.titled], backing: .buffered, defer: false)
        window.title = "Inspect"
        window.appearance = NSAppearance(named: .darkAqua)
        let host = window.contentView!
        let stacked = width < 520
        let rowHeight: CGFloat = 44
        let gap: CGFloat = 6
        let buttonSize: CGFloat = 28
        let barHeight = stacked ? rowHeight * 2 : rowHeight
        let mediaHeight: CGFloat = audio ? 96 : min(width * 9 / 16, height - barHeight)
        let display = MediaFixture(audio: audio)
        let bar = NSView()
        display.frame = NSRect(x: 0, y: height - mediaHeight, width: width, height: mediaHeight)
        bar.frame = NSRect(x: 0, y: height - mediaHeight - barHeight, width: width, height: barHeight)
        host.addSubview(display)
        host.addSubview(bar)
        let makeButton: (String, String) -> NSButton = { symbol, title in
            let button = NSButton(image: NSImage(systemSymbolName: symbol, accessibilityDescription: title)!, target: nil, action: nil)
            button.isBordered = false
            return button
        }
        let back = makeButton("backward.end.fill", "Previous frame")
        let play = makeButton("play.fill", "Play")
        let forward = makeButton("forward.end.fill", "Next frame")
        let info = makeButton("info.circle", "Info")
        let time = NSTextField(labelWithString: stacked ? "00:01 / 00:04" : "00:00:01.08 / 00:00:04.00")
        time.font = .monospacedSystemFont(ofSize: NSFont.systemFontSize, weight: .regular)
        time.alignment = .right
        let slider = NSSlider(value: 0.27, minValue: 0, maxValue: 1, target: nil, action: nil)
        let firstCenter = barHeight - rowHeight / 2
        let secondCenter = rowHeight / 2
        let trailing = width - gap - buttonSize
        var x = gap
        for button in [back, play, forward] {
            button.frame = NSRect(x: x, y: secondCenter - buttonSize / 2, width: buttonSize, height: buttonSize)
            bar.addSubview(button)
            x += buttonSize + gap
        }
        info.frame = NSRect(x: trailing, y: firstCenter - buttonSize / 2, width: buttonSize, height: buttonSize)
        let timeSize = time.fittingSize
        let timeX = stacked ? x : max(trailing - gap - ceil(timeSize.width), x)
        let timeWidth = stacked ? width - gap - x : min(ceil(timeSize.width), trailing - gap - x)
        time.frame = NSRect(x: timeX, y: secondCenter - timeSize.height / 2, width: timeWidth, height: timeSize.height)
        let sliderX = stacked ? gap : x
        let sliderRight = stacked ? trailing - gap : timeX - gap
        let sliderH = slider.fittingSize.height
        slider.frame = NSRect(x: sliderX, y: firstCenter - sliderH / 2, width: sliderRight - sliderX, height: sliderH)
        for control in [time, slider, info] { bar.addSubview(control) }
        window.makeKeyAndOrderFront(nil)
        host.layoutSubtreeIfNeeded()
        for control in [back, play, forward, info, time, slider] {
            let frame = control.convert(control.bounds, to: host)
            precondition(host.bounds.contains(frame), "\(width) × \(height): \(control) \(frame)")
        }
        precondition(display.frame.maxY == host.bounds.maxY && bar.frame.maxY == display.frame.minY)
        precondition(back.frame.midY == play.frame.midY && play.frame.midY == forward.frame.midY && forward.frame.midY == time.frame.midY)
        precondition(back.frame.maxX < play.frame.minX && play.frame.maxX < forward.frame.minX)
        precondition(slider.frame.midY == info.frame.midY && time.frame.width >= timeSize.width)
        try capture(host, name: "inspect-\(audio ? "audio" : "video")-\(Int(width))-\(Int(height))")
        print("\(Int(width)) × \(Int(height)) \(audio ? "audio" : "video"): previous, play/pause, next, seek and one readout visible in \(stacked ? "stacked" : "wide") layout")
        window.orderOut(nil)
    }

    static func settings() throws {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 760, height: 520), styleMask: [.titled], backing: .buffered, defer: false)
        window.title = "Properties"
        let sidebar = NSScrollView()
        let labels = [("slider.horizontal.3", "Track"), ("info.circle", "Info")]
        let rows = labels.map { icon, title -> NSStackView in
            let row = NSStackView(views: [NSImageView(image: NSImage(systemSymbolName: icon, accessibilityDescription: title)!), NSTextField(labelWithString: title)])
            row.spacing = 10
            return row
        }
        let page = NSStackView(views: rows)
        page.orientation = .vertical
        page.alignment = .leading
        page.setFrameSize(NSSize(width: 210, height: 66))
        sidebar.documentView = page
        let form = NSView()
        let search = NSSearchField()
        search.placeholderString = "Search settings"
        let done = NSButton(title: "Done", target: nil, action: nil)
        func pointer<T: AnyObject>(_ object: T) -> UnsafeRawPointer {
            UnsafeRawPointer(Unmanaged.passUnretained(object).toOpaque())
        }
        layoutSettings(pointer(window), pointer(sidebar), pointer(form), pointer(search), pointer(done), nil)
        window.makeKeyAndOrderFront(nil)
        let host = window.contentView!
        host.layoutSubtreeIfNeeded()
        precondition(search.frame.minX > sidebar.frame.minX && search.frame.maxX < form.frame.minX)
        precondition(sidebar.frame.maxX == form.frame.minX)
        precondition(window.makeFirstResponder(search))
        print("Properties mounts the shared settings search and icon sidebar flush with its content")
        try capture(host, name: "properties")
        window.orderOut(nil)
    }

    static func capture(_ view: NSView, name: String) throws {
        let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds)!
        view.cacheDisplay(in: view.bounds, to: bitmap)
        let url = URL(fileURLWithPath: ProcessInfo.processInfo.environment["RUNNER_TEMP"]!).appendingPathComponent(name + ".png")
        try bitmap.representation(using: .png, properties: [:])!.write(to: url)
    }
}
