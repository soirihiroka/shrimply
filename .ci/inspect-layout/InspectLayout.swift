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
        for width: CGFloat in [320, 580] {
            for audio in [false, true] { try check(width: width, audio: audio) }
        }
        try settings()
    }

    static func check(width: CGFloat, audio: Bool) throws {
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: width, height: 410), styleMask: [.titled], backing: .buffered, defer: false)
        window.title = "Inspect"
        window.appearance = NSAppearance(named: .darkAqua)
        let host = window.contentView!
        let display = MediaFixture(audio: audio)
        let spinner = NSProgressIndicator()
        spinner.style = .spinning
        spinner.controlSize = .small
        let media = NSView()
        let slider = NSSlider(value: 0.27, minValue: 0, maxValue: 1, target: nil, action: nil)
        let elapsed = NSTextField(labelWithString: "00:00:01.08")
        let duration = NSTextField(labelWithString: "00:00:04.00")
        for label in [elapsed, duration] {
            label.font = .monospacedDigitSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)
        }
        let play = NSButton(image: NSImage(systemSymbolName: "play.fill", accessibilityDescription: "Play")!, target: nil, action: nil)
        let info = NSButton(image: NSImage(systemSymbolName: "info.circle", accessibilityDescription: "Info")!, target: nil, action: nil)
        let row = NSStackView(views: [elapsed, NSView(), play, NSView(), duration, info])
        row.spacing = 6
        row.alignment = .centerY
        row.distribution = .fill
        for view in [media, slider, row] {
            view.translatesAutoresizingMaskIntoConstraints = false
            host.addSubview(view)
        }
        for view in [display, spinner] {
            view.translatesAutoresizingMaskIntoConstraints = false
            media.addSubview(view)
        }
        let height = audio ? 96 : width * 9 / 16
        NSLayoutConstraint.activate([
            media.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            media.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            media.topAnchor.constraint(equalTo: host.topAnchor),
            display.leadingAnchor.constraint(equalTo: media.leadingAnchor),
            display.trailingAnchor.constraint(equalTo: media.trailingAnchor),
            display.topAnchor.constraint(equalTo: media.topAnchor),
            display.bottomAnchor.constraint(equalTo: media.bottomAnchor),
            display.heightAnchor.constraint(equalToConstant: height),
            spinner.centerXAnchor.constraint(equalTo: media.centerXAnchor),
            spinner.centerYAnchor.constraint(equalTo: media.centerYAnchor),
            spinner.widthAnchor.constraint(equalToConstant: 16),
            spinner.heightAnchor.constraint(equalToConstant: 16),
            slider.leadingAnchor.constraint(equalTo: host.leadingAnchor, constant: 8),
            slider.trailingAnchor.constraint(equalTo: host.trailingAnchor, constant: -8),
            slider.topAnchor.constraint(equalTo: media.bottomAnchor),
            row.leadingAnchor.constraint(equalTo: slider.leadingAnchor),
            row.trailingAnchor.constraint(equalTo: slider.trailingAnchor),
            row.topAnchor.constraint(equalTo: slider.bottomAnchor),
            play.centerXAnchor.constraint(equalTo: row.centerXAnchor),
        ])
        window.makeKeyAndOrderFront(nil)
        host.layoutSubtreeIfNeeded()
        let first = play.convert(play.bounds, to: host)
        spinner.isHidden = true
        host.layoutSubtreeIfNeeded()
        let second = play.convert(play.bounds, to: host)
        let field = display.convert(display.bounds, to: host)
        precondition(abs(field.width - width) < 0.5 && abs(field.maxY - host.bounds.maxY) < 0.5)
        precondition(abs(field.height - height) < 0.5)
        precondition(abs(first.midX - width / 2) < 0.5 && first == second, "\(first) \(second)")
        let centers = [elapsed, play, duration, info].map { $0.convert($0.bounds, to: host).midY }
        precondition(centers.max()! - centers.min()! < 0.5, "\(centers)")
        try capture(host, name: "inspect-\(audio ? "audio" : "video")-\(Int(width))")
        print("\(Int(width))pt \(audio ? "audio" : "video"): flush media, centered Play, aligned labels, no loading shift")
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
