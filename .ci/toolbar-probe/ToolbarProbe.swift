import AppKit

@MainActor
final class ToolbarProbe: NSObject, NSToolbarDelegate {
    let before: Bool
    let artwork: String
    private let panels = ["inspector", "timeline", "scopes"]
    private var activated: [String] = []

    init(before: Bool, artwork: String) {
        self.before = before
        self.artwork = artwork
    }

    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        (panels + ["project-title"]).map(NSToolbarItem.Identifier.init(rawValue:))
            + [.flexibleSpace, .init("export"), .init("project-options")]
    }

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        toolbarDefaultItemIdentifiers(toolbar)
    }

    func toolbar(_ toolbar: NSToolbar, itemForItemIdentifier identifier: NSToolbarItem.Identifier,
                 willBeInsertedIntoToolbar: Bool) -> NSToolbarItem? {
        let name = identifier.rawValue
        if name == "project-options" {
            let item = NSMenuToolbarItem(itemIdentifier: identifier)
            item.label = "Project Options"
            item.image = NSImage(systemSymbolName: "ellipsis.circle", accessibilityDescription: item.label)
            item.menu = NSMenu()
            item.menu.addItem(withTitle: "Open Project", action: nil, keyEquivalent: "")
            item.showsIndicator = true
            item.isBordered = true
            return item
        }
        let item = NSToolbarItem(itemIdentifier: identifier)
        item.label = name
        if name == "project-title" {
            item.view = NSTextField(labelWithString: "Project Title")
        } else {
            item.target = self
            item.action = #selector(activate(_:))
            if panels.contains(name) {
                let image = NSImage(contentsOfFile: "\(artwork)/\(name).pdf")!
                image.size = NSSize(width: 16, height: 16)
                image.isTemplate = true
                item.image = image
                item.isNavigational = before
                item.isBordered = !before
            } else {
                item.image = NSImage(systemSymbolName: "square.and.arrow.up", accessibilityDescription: name)
                item.isBordered = true
            }
        }
        return item
    }

    @objc func activate(_ sender: NSToolbarItem) {
        activated.append(sender.itemIdentifier.rawValue)
    }

    func verify(_ window: NSWindow) {
        for name in panels + ["export"] {
            let item = window.toolbar!.items.first { $0.itemIdentifier.rawValue == name }!
            precondition(item.isVisible && item.isEnabled)
            precondition(item.isBordered == (!before || name == "export"))
            precondition(NSApp.sendAction(item.action!, to: item.target, from: item))
        }
        precondition(activated == panels + ["export"])
    }
}

@main
struct Main {
    static func main() throws {
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        app.finishLaunching()
        app.activate(ignoringOtherApps: true)
        let output = CommandLine.arguments[1]
        for before in [true, false] {
            let delegate = ToolbarProbe(before: before, artwork: output)
            let window = makeWindow(.editor, title: "Toolbar Probe",
                                    size: NSSize(width: 960, height: 300), minimum: .zero)
            installToolbar(Unmanaged.passUnretained(window).toOpaque(), WindowRole.editor.rawValue,
                           Unmanaged.passUnretained(delegate).toOpaque())
            window.contentView!.wantsLayer = true
            window.contentView!.layer!.backgroundColor = NSColor.windowBackgroundColor.cgColor
            window.center()
            window.makeKeyAndOrderFront(nil)
            withExtendedLifetime(delegate) {
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.8))
                delegate.verify(window)
                let mode = before ? "before" : "after"
                let capture = Process()
                capture.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
                capture.arguments = ["-x", "-o", "-l\(window.windowNumber)", "\(output)/\(mode).png"]
                do {
                    try capture.run()
                    capture.waitUntilExit()
                    precondition(capture.terminationStatus == 0, "Window screenshot failed")
                } catch {
                    fatalError("Window screenshot failed: \(error)")
                }
                print("Verified visible and enabled actions for \(mode) toolbar")
                window.orderOut(nil)
            }
        }
    }
}
