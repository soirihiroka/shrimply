import AppKit

@MainActor
final class Divider: NSObject, NSSplitViewDelegate {
    var animating = false
    func splitView(_ split: NSSplitView, effectiveRect rect: NSRect, forDrawnRect drawn: NSRect, ofDividerAt index: Int) -> NSRect {
        if animating { return .zero }
        guard !rect.isEmpty else { return rect }
        return split.isVertical ? rect.insetBy(dx: -5, dy: 0) : rect.insetBy(dx: 0, dy: -5)
    }
    func splitView(_ split: NSSplitView, constrainSplitPosition proposed: CGFloat, ofSubviewAt index: Int) -> CGFloat {
        let total = split.isVertical ? split.bounds.width : split.bounds.height
        let available = max(0, total - split.dividerThickness)
        let limit = max(0, (split.isVertical ? total - 360 : total / 2) - 1)
        return available - min(limit, max(80, available - proposed))
    }
    func splitView(_ split: NSSplitView, shouldAdjustSizeOfSubview view: NSView) -> Bool {
        split.arrangedSubviews.first === view
    }
}

@main
struct Main {
    static func main() {
        let app = NSApplication.shared
        app.finishLaunching()
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 960, height: 480), styleMask: [.titled, .resizable], backing: .buffered, defer: false)
        let host = window.contentView!
        let split = NSSplitView(frame: host.bounds)
        let divider = Divider()
        let video = NSView()
        let viewer = NSStackView()
        viewer.translatesAutoresizingMaskIntoConstraints = false
        video.addSubview(viewer)
        NSLayoutConstraint.activate([
            viewer.leadingAnchor.constraint(equalTo: video.leadingAnchor),
            viewer.trailingAnchor.constraint(equalTo: video.trailingAnchor),
            viewer.topAnchor.constraint(equalTo: video.topAnchor),
            viewer.bottomAnchor.constraint(equalTo: video.bottomAnchor),
        ])
        let plot = NSView()
        let scope = NSBox()
        scope.boxType = .custom
        scope.titlePosition = .noTitle
        scope.borderWidth = 0
        scope.contentViewMargins = .zero
        scope.fillColor = .black
        scope.contentView = plot
        split.isVertical = true
        split.dividerStyle = .thin
        split.addArrangedSubview(video)
        split.addArrangedSubview(scope)
        split.delegate = divider
        split.translatesAutoresizingMaskIntoConstraints = false
        host.addSubview(split)
        NSLayoutConstraint.activate([
            split.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            split.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            split.topAnchor.constraint(equalTo: host.topAnchor),
            split.bottomAnchor.constraint(equalTo: host.bottomAnchor),
        ])
        window.makeKeyAndOrderFront(nil)
        host.layoutSubtreeIfNeeded()

        func frame(_ value: Double, show: Bool, animate: Bool = false) {
            let size = split.bounds.size
            let total = split.isVertical ? size.width : size.height
            let position = total - value
            let preview = position - (show ? split.dividerThickness : 0)
            let left = split.isVertical ? NSRect(x: 0, y: 0, width: preview, height: size.height)
                : NSRect(x: 0, y: 0, width: size.width, height: preview)
            let right = split.isVertical ? NSRect(x: position, y: 0, width: value, height: size.height)
                : NSRect(x: 0, y: position, width: size.width, height: value)
            if animate {
                scope.isHidden = false
                divider.animating = true
                NSAnimationContext.runAnimationGroup { context in
                    context.duration = 0.25
                    context.allowsImplicitAnimation = true
                    video.animator().frame = left
                    scope.animator().frame = right
                } completionHandler: {
                    scope.isHidden = !show
                    divider.animating = false
                }
                RunLoop.current.run(until: .now.addingTimeInterval(0.35))
            } else {
                scope.isHidden = !show
                video.frame = left
                scope.frame = right
            }
            host.layoutSubtreeIfNeeded()
        }

        func drag(offset: CGFloat, delta: CGFloat) {
            let center = split.isVertical ? video.frame.maxX : video.frame.maxY
            let point = NSPoint(x: split.isVertical ? center + 0.5 + offset : split.bounds.midX,
                                y: split.isVertical ? split.bounds.midY : center + 0.5 + offset)
            precondition(split.hitTest(split.convert(point, to: split.superview)) === split, "Divider could not be grabbed at offset \(offset)")
            let location = split.convert(point, to: nil)
            let target = NSPoint(x: location.x + (split.isVertical ? delta : 0),
                                 y: location.y - (split.isVertical ? 0 : delta))
            let start = ProcessInfo.processInfo.systemUptime
            func event(_ type: NSEvent.EventType, _ location: NSPoint, _ interval: TimeInterval) -> NSEvent {
                NSEvent.mouseEvent(with: type, location: location, modifierFlags: [], timestamp: start + interval, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
            }
            app.postEvent(event(.leftMouseDragged, target, 0.02), atStart: true)
            app.postEvent(event(.leftMouseUp, target, 0.03), atStart: false)
            split.mouseDown(with: event(.leftMouseDown, location, 0))
        }

        func check(_ actual: Double, _ expected: Double, _ operation: String) {
            print("\(operation) \(actual) points")
            precondition(abs(actual - expected) <= 1, "\(operation): \(actual) vs. \(expected)")
        }
        frame(0, show: false)
        check(video.frame.width, 960, "Hidden scopes leaves the full preview")
        frame(320, show: true, animate: true)
        check(scope.frame.width, 320, "Open scopes")
        drag(offset: 4, delta: -45)
        check(scope.frame.width, 365, "Drag from the wider hit area")
        drag(offset: -4, delta: -400)
        check(scope.frame.width, 599, "Scopes maximum")
        check(video.frame.width, 360, "Preview minimum")
        drag(offset: 4, delta: 600)
        check(scope.frame.width, 80, "Scopes minimum")
        window.setContentSize(NSSize(width: 600, height: 480))
        host.layoutSubtreeIfNeeded()
        split.isVertical = false
        frame(180, show: true)
        check(scope.frame.height, 180, "Stacked scopes")
        drag(offset: 4, delta: -45)
        check(scope.frame.height, 225, "Drag stacked divider")
        drag(offset: 4, delta: -85)
        check(scope.frame.height, 239, "Stacked maximum")
        frame(0, show: false, animate: true)
        precondition(scope.isHidden)
        check(video.frame.height, 480, "Collapsed stacked preview")
    }
}
