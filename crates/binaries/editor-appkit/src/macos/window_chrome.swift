import AppKit

enum WindowRole: Int32 {
    case launcher, editor, settings, sheet, about

    var style: NSWindow.StyleMask {
        switch self {
        case .launcher, .settings:
            [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        case .editor:
            [.titled, .closable, .miniaturizable, .resizable]
        case .about:
            [.titled, .closable, .fullSizeContentView]
        case .sheet:
            [.titled]
        }
    }
}

@MainActor
@_cdecl("shrimply_window_create")
public func createWindow(
    _ rawRole: Int32, _ title: UnsafeRawPointer,
    _ width: Double, _ height: Double, _ minimumWidth: Double, _ minimumHeight: Double
) -> UnsafeMutableRawPointer {
    let window = makeWindow(
        WindowRole(rawValue: rawRole)!,
        title: Unmanaged<NSString>.fromOpaque(title).takeUnretainedValue() as String,
        size: NSSize(width: width, height: height),
        minimum: NSSize(width: minimumWidth, height: minimumHeight)
    )
    return Unmanaged.passRetained(window).toOpaque()
}

@MainActor
func makeWindow(_ role: WindowRole, title: String, size: NSSize, minimum: NSSize) -> NSWindow {
    NSWindow.allowsAutomaticWindowTabbing = false
    let window = NSWindow(
        contentRect: NSRect(origin: .zero, size: size),
        styleMask: role.style, backing: .buffered, defer: false
    )
    window.isReleasedWhenClosed = false
    window.title = title
    window.contentMinSize = minimum
    switch role {
    case .launcher, .about:
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.isMovableByWindowBackground = true
        if role == .launcher {
            window.titlebarSeparatorStyle = .none
        } else {
            window.isOpaque = false
            window.backgroundColor = .clear
        }
    case .editor:
        window.tabbingMode = .disallowed
    case .settings, .sheet:
        break
    }
    return window
}

@MainActor
@_cdecl("shrimply_window_install_toolbar")
public func installToolbar(
    _ pointer: UnsafeRawPointer, _ rawRole: Int32, _ owner: UnsafeRawPointer?
) {
    let window = Unmanaged<NSWindow>.fromOpaque(pointer).takeUnretainedValue()
    let role = WindowRole(rawValue: rawRole)!
    let toolbar: NSToolbar
    switch role {
    case .launcher:
        toolbar = NSToolbar(identifier: "Launcher")
    case .editor:
        toolbar = NSToolbar(identifier: "Editor")
        toolbar.displayMode = .iconOnly
        toolbar.allowsUserCustomization = false
    case .settings:
        toolbar = NSToolbar(identifier: "Settings")
    case .about, .sheet:
        return
    }
    if let owner {
        toolbar.delegate = Unmanaged<AnyObject>.fromOpaque(owner).takeUnretainedValue() as? NSToolbarDelegate
    }
    window.toolbar = toolbar
    window.toolbarStyle = role == .settings ? .unified : .unifiedCompact
}

@MainActor
@_cdecl("shrimply_launcher_sidebar_layout")
public func layoutLauncherSidebar(
    _ windowPointer: UnsafeRawPointer, _ sidebarPointer: UnsafeRawPointer,
    _ identityPointer: UnsafeRawPointer, _ sourcesPointer: UnsafeRawPointer,
    _ menuPointer: UnsafeRawPointer
) {
    let window = Unmanaged<NSWindow>.fromOpaque(windowPointer).takeUnretainedValue()
    let sidebar = Unmanaged<NSView>.fromOpaque(sidebarPointer).takeUnretainedValue()
    let identity = Unmanaged<NSView>.fromOpaque(identityPointer).takeUnretainedValue()
    let sources = Unmanaged<NSView>.fromOpaque(sourcesPointer).takeUnretainedValue()
    let menu = Unmanaged<NSView>.fromOpaque(menuPointer).takeUnretainedValue()
    NSLayoutConstraint.activate([
        NSLayoutConstraint(item: identity, attribute: .top, relatedBy: .equal,
                           toItem: window.contentLayoutGuide, attribute: .top, multiplier: 1, constant: 12),
        identity.leadingAnchor.constraint(equalTo: sidebar.leadingAnchor, constant: 12),
        identity.trailingAnchor.constraint(equalTo: sidebar.trailingAnchor, constant: -12),
        identity.heightAnchor.constraint(equalToConstant: 56),
        sources.topAnchor.constraint(equalTo: identity.bottomAnchor, constant: 8),
        sources.leadingAnchor.constraint(equalTo: sidebar.leadingAnchor, constant: 4),
        sources.trailingAnchor.constraint(equalTo: sidebar.trailingAnchor, constant: -4),
        sources.bottomAnchor.constraint(equalTo: menu.topAnchor, constant: -8),
        menu.leadingAnchor.constraint(equalTo: sidebar.leadingAnchor, constant: 12),
        menu.bottomAnchor.constraint(equalTo: sidebar.bottomAnchor, constant: -20),
        menu.widthAnchor.constraint(equalToConstant: 40),
        menu.heightAnchor.constraint(equalToConstant: 36),
    ])
}

@MainActor
@_cdecl("shrimply_settings_server_controls")
public func makeServerControls(_ owner: UnsafeRawPointer, _ descriptions: UnsafeRawPointer) -> UnsafeMutableRawPointer {
    let target = Unmanaged<AnyObject>.fromOpaque(owner).takeUnretainedValue()
    let labels = Unmanaged<NSArray>.fromOpaque(descriptions).takeUnretainedValue() as! [String]
    let images = [
        NSImage(named: NSImage.addTemplateName)!,
        NSImage(named: NSImage.removeTemplateName)!,
        NSImage(systemSymbolName: "pencil", accessibilityDescription: labels[2])!,
    ]
    let control = NSSegmentedControl(images: images, trackingMode: .momentary, target: target,
                                    action: NSSelectorFromString("changeSettingsServerList:"))
    control.segmentStyle = .smallSquare
    control.controlSize = .small
    for (index, label) in labels.enumerated() {
        control.setToolTip(label, forSegment: index)
    }
    return Unmanaged.passRetained(control).toOpaque()
}
