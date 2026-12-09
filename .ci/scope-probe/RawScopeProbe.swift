import AppKit

@MainActor
final class Delegate: NSObject, NSSplitViewDelegate {
    func splitView(_ split: NSSplitView, constrainMinCoordinate proposed: CGFloat, ofSubviewAt index: Int) -> CGFloat {
        split.isVertical ? 360 : split.bounds.height / 2
    }
    func splitView(_ split: NSSplitView, constrainMaxCoordinate proposed: CGFloat, ofSubviewAt index: Int) -> CGFloat {
        (split.isVertical ? split.bounds.width : split.bounds.height) - split.dividerThickness - 80
    }
}

@main
struct Main {
    static func main() {
        let app = NSApplication.shared
        app.finishLaunching()
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 960, height: 480), styleMask: [.titled, .resizable], backing: .buffered, defer: false)
        let host = window.contentView!
        let view = NSSplitView(frame: host.bounds)
        let delegate = Delegate()
        view.delegate = delegate
        let video = NSView(frame: NSRect(x: 0, y: 0, width: 639, height: 480))
        let scope = NSView(frame: NSRect(x: 640, y: 0, width: 320, height: 480))
        view.isVertical = true
        view.dividerStyle = .thin
        view.addArrangedSubview(video)
        view.addArrangedSubview(scope)
        view.translatesAutoresizingMaskIntoConstraints = false
        host.addSubview(view)
        NSLayoutConstraint.activate([
            view.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            view.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            view.topAnchor.constraint(equalTo: host.topAnchor),
            view.bottomAnchor.constraint(equalTo: host.bottomAnchor),
        ])
        window.makeKeyAndOrderFront(nil)
        host.layoutSubtreeIfNeeded()
        func log(_ label: String) {
            print("raw \(label) \(view.bounds), \(video.frame), \(scope.frame), min \(view.minPossiblePositionOfDivider(at: 0)), max \(view.maxPossiblePositionOfDivider(at: 0))")
        }
        log("open")
        view.setPosition(540, ofDividerAt: 0)
        log("immediate")
        host.layoutSubtreeIfNeeded()
        log("layout")
        let point = view.convert(NSPoint(x: video.frame.maxX + 0.5, y: view.bounds.midY), to: nil)
        let target = NSPoint(x: point.x - 45, y: point.y)
        let start = ProcessInfo.processInfo.systemUptime
        func event(_ type: NSEvent.EventType, _ location: NSPoint, _ interval: TimeInterval) -> NSEvent {
            NSEvent.mouseEvent(with: type, location: location, modifierFlags: [], timestamp: start + interval, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
        }
        app.postEvent(event(.leftMouseDragged, target, 0.02), atStart: true)
        app.postEvent(event(.leftMouseUp, target, 0.03), atStart: false)
        view.mouseDown(with: event(.leftMouseDown, point, 0))
        log("drag")
        scope.isHidden = true
        view.adjustSubviews()
        log("hidden")
        view.isVertical = false
        scope.isHidden = false
        view.setPosition(299, ofDividerAt: 0)
        log("stacked")
        withExtendedLifetime(delegate) {}
    }
}
