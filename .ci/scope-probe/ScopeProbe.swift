import AppKit

@MainActor
final class ScopesController: NSSplitViewController {
    override func splitView(_ splitView: NSSplitView, effectiveRect proposed: NSRect, forDrawnRect drawn: NSRect, ofDividerAt index: Int) -> NSRect {
        let rect = super.splitView(splitView, effectiveRect: proposed, forDrawnRect: drawn, ofDividerAt: index)
        guard !rect.isEmpty else { return rect }
        return splitView.isVertical ? rect.insetBy(dx: -5, dy: 0) : rect.insetBy(dx: 0, dy: -5)
    }
}

@MainActor
class ScopePane {
    let controller: NSSplitViewController
    let fixed: Bool
    let plot = NSView()
    let viewer = NSStackView()
    let video: NSSplitViewItem
    let scopes: NSSplitViewItem
    var saved: [CGFloat] = [0, 0]
    var previousSize = NSSize.zero
    var open = false

    init(fixed: Bool) {
        self.fixed = fixed
        controller = fixed ? ScopesController() : NSSplitViewController()
        let rail = NSView()
        rail.widthAnchor.constraint(equalToConstant: 44).isActive = true
        let canvas = NSView()
        canvas.setContentHuggingPriority(.defaultLow, for: .horizontal)
        canvas.setContentHuggingPriority(.defaultLow, for: .vertical)
        viewer.orientation = .horizontal
        viewer.alignment = .centerY
        viewer.spacing = 0
        viewer.addArrangedSubview(rail)
        viewer.addArrangedSubview(canvas)
        NSLayoutConstraint.activate([
            viewer.topAnchor.constraint(equalTo: canvas.topAnchor),
            viewer.bottomAnchor.constraint(equalTo: canvas.bottomAnchor)
        ])
        let box = NSBox()
        box.boxType = .custom
        box.borderWidth = 0
        box.titlePosition = .noTitle
        box.contentViewMargins = .zero
        box.fillColor = .black
        box.contentView = plot
        let left = NSViewController()
        left.view = viewer
        let right = NSViewController()
        right.view = box
        video = NSSplitViewItem(viewController: left)
        scopes = NSSplitViewItem(viewController: right)
        split.isVertical = true
        split.dividerStyle = .thin
        scopes.canCollapse = true
        scopes.holdingPriority = .defaultHigh
        scopes.collapseBehavior = .preferResizingSiblingsWithFixedSplitView
        controller.addSplitViewItem(video)
        controller.addSplitViewItem(scopes)
        scopes.isCollapsed = true
    }

    var split: NSSplitView { controller.splitView }
    var stacked: Bool { !split.isVertical }
    var index: Int { stacked ? 1 : 0 }
    var extent: CGFloat { stacked ? plot.bounds.height : plot.bounds.width }
    var total: CGFloat { stacked ? split.bounds.height : split.bounds.width }
    var divider: CGFloat { total - extent - split.dividerThickness }

    func remember() {
        if !scopes.isCollapsed { saved[index] = extent }
    }

    func prefer() -> CGFloat {
        let limit = max(0, (stacked ? total / 2 : total - 360) - 1)
        let preferred = saved[index] > 0 ? saved[index] : (stacked ? 180 : 320)
        let target = max(min(80, limit), min(preferred, limit))
        if !fixed && total > 0 { scopes.preferredThicknessFraction = target / total }
        return target
    }

    func setOpen(_ open: Bool) {
        updateOrientation()
        remember()
        if open && !fixed { _ = prefer() }
        self.open = open
        scopes.isCollapsed = !open
        if open && fixed { restore() }
    }

    func restore() {
        split.layoutSubtreeIfNeeded()
        split.setPosition(max(0, total - prefer() - split.dividerThickness), ofDividerAt: 0)
    }

    func updateOrientation() {
        let size = split.bounds.size
        guard size != previousSize else { return }
        previousSize = size
        let stack = size.width < 681
        let changed = stack != stacked
        if changed {
            remember()
            if fixed {
                open = !scopes.isCollapsed
                scopes.isCollapsed = true
            }
            split.isVertical = !stack
        }
        let videoMin = stack ? total / 2 : 360
        if fixed {
            let limit = max(0, total - videoMin - 1)
            scopes.minimumThickness = min(80, limit)
            scopes.maximumThickness = limit
        } else {
            video.minimumThickness = videoMin
            scopes.minimumThickness = min(80, max(0, total - videoMin - split.dividerThickness))
        }
        if changed && fixed {
            scopes.isCollapsed = !open
            if open { restore() }
        } else if changed && !scopes.isCollapsed {
            let target = prefer()
            split.adjustSubviews()
            split.setPosition(max(0, total - target - split.dividerThickness), ofDividerAt: 0)
        }
    }

    func log(_ name: String) {
        let panes = split.arrangedSubviews.map(\.frame)
        print("\(name): bounds \(split.bounds), stacked \(stacked), plot \(extent), panes \(panes), saved \(saved), collapsed \(scopes.isCollapsed), range \(split.minPossiblePositionOfDivider(at: 0))...\(split.maxPossiblePositionOfDivider(at: 0))")
    }

    func drag(_ window: NSWindow, offset: CGFloat, change: CGFloat) {
        let point = divider + split.dividerThickness / 2
        let location = NSPoint(x: stacked ? split.bounds.midX : point + offset, y: stacked ? point + offset : split.bounds.midY)
        let target = NSPoint(x: location.x + (stacked ? 0 : change), y: location.y + (stacked ? change : 0))
        let from = split.convert(location, to: nil)
        let to = split.convert(target, to: nil)
        let hit = split.hitTest(split.convert(location, to: split.superview))
        let start = ProcessInfo.processInfo.systemUptime
        func event(_ type: NSEvent.EventType, _ position: NSPoint, _ time: TimeInterval) -> NSEvent {
            NSEvent.mouseEvent(with: type, location: position, modifierFlags: [], timestamp: start + time, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
        }
        let before = extent
        if fixed && abs(offset) <= 4 {
            precondition(hit === split, "Expected divider hit at offset \(offset)")
        }
        NSApp.postEvent(event(.leftMouseDragged, to, 0.02), atStart: true)
        NSApp.postEvent(event(.leftMouseUp, to, 0.03), atStart: false)
        window.sendEvent(event(.leftMouseDown, from, 0))
        wait()
        print("drag offset \(offset) change \(change) hit \(String(describing: hit.map { type(of: $0) })) extent \(before) -> \(extent)")
    }
}

@MainActor func wait() { RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.15)) }

@main
struct Main {
    static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        app.finishLaunching()
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 960, height: 480), styleMask: [.titled, .resizable], backing: .buffered, defer: false)
        let pane = ScopePane(fixed: CommandLine.arguments.contains("fixed"))
        let host = window.contentView!
        let splitView = pane.controller.view
        splitView.translatesAutoresizingMaskIntoConstraints = false
        host.addSubview(splitView)
        NSLayoutConstraint.activate([
            splitView.leadingAnchor.constraint(equalTo: host.leadingAnchor),
            splitView.trailingAnchor.constraint(equalTo: host.trailingAnchor),
            splitView.topAnchor.constraint(equalTo: host.topAnchor),
            splitView.bottomAnchor.constraint(equalTo: host.bottomAnchor),
        ])
        window.center()
        window.makeKeyAndOrderFront(nil)
        app.activate()
        wait()
        host.layoutSubtreeIfNeeded()
        pane.setOpen(true)
        wait()
        pane.log("open")
        if pane.fixed {
            precondition(abs(pane.extent - 320) <= 1, "Expected an initial width of 320, got \(pane.extent)")
        }
        for offset in [0.0, 2, -3, 4.0] {
            pane.drag(window, offset: offset, change: -45)
        }
        pane.split.setPosition(pane.total - 420 - pane.split.dividerThickness, ofDividerAt: 0)
        wait()
        pane.log("wide drags")
        if pane.fixed {
            precondition(abs(pane.extent - 420) <= 1, "Expected scope width 420 after divider movement, got \(pane.extent)")
        }
        for width in [720.0, 960, 600, 960] {
            window.setContentSize(NSSize(width: width, height: 480))
            wait()
            host.layoutSubtreeIfNeeded()
            pane.updateOrientation()
            wait()
            pane.log("window \(width)")
            if width == 600 {
                if pane.fixed {
                    precondition(pane.stacked && !pane.scopes.isCollapsed && abs(pane.extent - 180) <= 1, "Expected a visible 180pt stacked scope")
                }
                pane.drag(window, offset: 0, change: -42)
                pane.drag(window, offset: 4, change: -30)
            }
        }
        pane.setOpen(false)
        wait()
        pane.setOpen(true)
        wait()
        pane.log("reopened")
        if pane.fixed {
            precondition(!pane.stacked && !pane.scopes.isCollapsed && pane.extent >= 80 && pane.extent <= 599)
        }
    }
}
