import AppKit

@MainActor
private final class LauncherProjectScroll: NSScrollView {
    private static let refreshDistance: CGFloat = 64
    private weak var refreshTarget: AnyObject?
    private var pull: CGFloat = 0

    init(frame: NSRect, target: AnyObject) {
        refreshTarget = target
        super.init(frame: frame)
        drawsBackground = false
        hasVerticalScroller = true
        autohidesScrollers = true
        verticalScrollElasticity = .allowed
        autoresizingMask = [.width, .height]
    }

    required init?(coder: NSCoder) { fatalError("LauncherProjectScroll requires a refresh target") }

    override func scrollWheel(with event: NSEvent) {
        if event.phase.contains(.began) { pull = 0 }
        if event.hasPreciseScrollingDeltas, event.momentumPhase.isEmpty,
           event.phase.contains(.began) || event.phase.contains(.changed) {
            if let documentView,
               documentVisibleRect.minY <= documentView.bounds.minY - contentInsets.top,
               abs(event.scrollingDeltaY) > abs(event.scrollingDeltaX) {
                pull = max(0, pull + event.scrollingDeltaY)
            } else {
                pull = 0
            }
        }
        super.scrollWheel(with: event)
        if event.phase.contains(.ended) || event.phase.contains(.cancelled) {
            let refresh = event.phase.contains(.ended) && pull >= Self.refreshDistance
            pull = 0
            if refresh, let refreshTarget {
                NSApp.sendAction(NSSelectorFromString("refreshLauncherProjects:"), to: refreshTarget, from: self)
            }
        }
    }
}

@MainActor
@_cdecl("shrimply_launcher_project_scroll")
public func makeLauncherProjectScroll(
    _ owner: UnsafeRawPointer, _ width: Double, _ height: Double
) -> UnsafeMutableRawPointer {
    let target = Unmanaged<AnyObject>.fromOpaque(owner).takeUnretainedValue()
    let scroll = LauncherProjectScroll(
        frame: NSRect(x: 0, y: 0, width: width, height: height), target: target
    )
    return Unmanaged.passRetained(scroll).toOpaque()
}

@MainActor
@_cdecl("shrimply_launcher_main_menu")
public func installLauncherMainMenu(_ owner: UnsafeRawPointer) {
    let target = Unmanaged<AnyObject>.fromOpaque(owner).takeUnretainedValue()
    let bar = NSMenu()
    func menu(_ title: String) -> NSMenu {
        let menu = NSMenu(title: title)
        bar.addItem(withTitle: title, action: nil, keyEquivalent: "").submenu = menu
        return menu
    }
    func command(
        _ menu: NSMenu, _ title: String, _ selector: String, _ key: String = "",
        target: AnyObject? = nil, modifiers: NSEvent.ModifierFlags = [.command]
    ) {
        let item = menu.addItem(withTitle: title, action: NSSelectorFromString(selector), keyEquivalent: key)
        item.target = target
        item.keyEquivalentModifierMask = modifiers
    }

    let application = menu("Shrimply")
    command(application, "About Shrimply", "showLauncherAbout:", target: target)
    application.addItem(.separator())
    command(application, "Settings…", "showSettings:", ",", target: target)
    application.addItem(.separator())
    command(application, "Hide Shrimply", "hide:", "h", target: NSApp)
    command(application, "Quit Shrimply", "terminate:", "q", target: NSApp)

    let file = menu("File")
    command(file, "New Project…", "createProject:", "n", target: target)
    command(file, "Open Project…", "openProject:", "o", target: target)
    file.addItem(.separator())
    command(file, "Refresh Projects", "refreshLauncherProjects:", "r", target: target)
    command(file, "Close Window", "performClose:", "w")

    let edit = menu("Edit")
    command(edit, "Undo", "undo:", "z")
    command(edit, "Redo", "redo:", "z", modifiers: [.command, .shift])
    edit.addItem(.separator())
    command(edit, "Cut", "cut:", "x")
    command(edit, "Copy", "copy:", "c")
    command(edit, "Paste", "paste:", "v")
    command(edit, "Select All", "selectAll:", "a")

    let window = menu("Window")
    command(window, "Minimize", "performMiniaturize:", "m")
    command(window, "Zoom", "performZoom:")
    NSApp.mainMenu = bar
    NSApp.windowsMenu = window
}
