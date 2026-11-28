import AppKit
import SwiftUI

@MainActor
@_cdecl("shrimply_settings_form_create")
public func createSettingsForm() -> UnsafeMutableRawPointer {
    let host = NSHostingView(rootView: SettingsForm())
    host.sizingOptions = []
    return Unmanaged.passRetained(host).toOpaque()
}

@MainActor
@_cdecl("shrimply_settings_form_update")
public func updateSettingsForm(
    _ host: UnsafeRawPointer, _ page: UnsafeRawPointer, _ sections: UnsafeRawPointer
) {
    let view = Unmanaged<NSHostingView<SettingsForm>>.fromOpaque(host).takeUnretainedValue()
    view.rootView = SettingsForm(
        page: Unmanaged<NSString>.fromOpaque(page).takeUnretainedValue() as String,
        sections: Unmanaged<NSArray>.fromOpaque(sections).takeUnretainedValue() as? [[Any]] ?? []
    )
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
    let buttons = zip(images, labels).enumerated().map { index, pair in
        let button = NSButton(image: pair.0, target: target, action: NSSelectorFromString("changeSettingsServerList:"))
        button.isBordered = false
        button.tag = index
        button.toolTip = pair.1
        button.setAccessibilityLabel(pair.1)
        return button
    }
    return Unmanaged.passRetained(buttons as NSArray).toOpaque()
}

private struct SettingsForm: View {
    var page = ""
    var sections: [[Any]] = []

    private var hasServerLists: Bool {
        sections.contains { ($0.dropFirst().first as? [Any])?.first is NSScrollView }
    }

    var body: some View {
        Group {
            if hasServerLists {
                ScrollView {
                    VStack(alignment: .leading, spacing: 24) {
                        groups
                    }
                    .padding(20)
                }
            } else {
                Form { groups }
                    .formStyle(.grouped)
            }
        }
        .id(page)
    }

    private var groups: some View {
        ForEach(sections.indices, id: \.self) { index in
            let section = sections[index]
            let title = section.first as? String ?? ""
            if hasServerLists {
                VStack(alignment: .leading, spacing: 8) {
                    if !title.isEmpty {
                        Text(title).font(.headline)
                    }
                    VStack(spacing: 0) {
                        rows(section)
                    }
                    .background(.fill.quaternary)
                    .clipShape(.rect(cornerRadius: 12))
                }
            } else {
                Section {
                    rows(section)
                } header: {
                    if !title.isEmpty {
                        Text(title)
                    }
                }
            }
        }
    }

    private func rows(_ section: [Any]) -> some View {
        ForEach(section.indices.dropFirst(), id: \.self) { row in
            let parts = section[row] as? [Any] ?? []
            let inset = hasServerLists && !(parts.first is NSScrollView)
            if hasServerLists && row > 1 {
                Divider()
            }
            SettingsRow(parts: parts)
                .padding(.horizontal, inset ? 10 : 0)
                .padding(.vertical, inset ? 8 : 0)
        }
    }
}

private struct SettingsRow: View {
    let parts: [Any]

    var body: some View {
        if let list = parts.first as? NSScrollView {
            ServerRows(list: list, actions: parts[1] as! [NSButton], check: parts.dropFirst(2).first as? NSButton)
                .id(ObjectIdentifier(list))
        } else {
            let title = parts.first as? String ?? ""
            let subtitle = parts.dropFirst().first as? String ?? ""
            if title.isEmpty && subtitle.isEmpty {
                HStack {
                    Spacer()
                    accessory
                }
            } else {
                LabeledContent {
                    accessory
                } label: {
                    if !title.isEmpty {
                        Text(title)
                    }
                    if !subtitle.isEmpty {
                        Text(subtitle)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
                .labeledContentStyle(CenteredSettingsRow())
            }
        }
    }

    @ViewBuilder
    private var accessory: some View {
        let value = parts.dropFirst(2).first
        if let view = value as? NSView {
            let numberPicker = (view as? NSStackView)?.arrangedSubviews.last is NSStepper
            AppKitControl(view: view, fullWidth: false)
                .controlSize(view is NSSwitch ? .mini : .small)
                .id(numberPicker ? nil : ObjectIdentifier(view))
        } else if let text = value as? String {
            Text(text)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.trailing)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: 360, alignment: .trailing)
                .textSelection(.enabled)
        }
    }
}

private struct CenteredSettingsRow: LabeledContentStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                configuration.label
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            configuration.content
        }
    }
}

private struct ServerRows: View {
    let list: NSScrollView
    let actions: [NSButton]
    let check: NSButton?

    var body: some View {
        VStack(spacing: 0) {
            AppKitControl(view: list, fullWidth: true)
            Divider()
            HStack(spacing: 0) {
                icon(actions[0])
                Divider().frame(height: 14)
                icon(actions[1])
                Spacer()
                icon(actions[2])
                if let check {
                    AppKitControl(view: check, fullWidth: false, fullHeight: true)
                }
            }
            .frame(height: 24)
            .background(.fill.quaternary)
        }
    }

    private func icon(_ button: NSButton) -> some View {
        AppKitControl(view: button, fullWidth: true, fullHeight: true)
            .frame(width: 24, height: 24)
    }
}

private struct AppKitControl: NSViewRepresentable {
    let view: NSView
    let fullWidth: Bool
    var fullHeight = false

    func makeNSView(context: Context) -> NSView {
        guard fullHeight else { return view }
        // Rust updates the native button's enabled state as the table selection changes.
        (view as? NSControl)?.controlSize = .small
        let container = NSView(frame: view.frame)
        view.frame = container.bounds
        view.autoresizingMask = [.width, .height]
        container.addSubview(view)
        return container
    }

    func updateNSView(_ nsView: NSView, context: Context) {
        guard nsView !== view, let current = nsView as? NSStackView,
              let next = view as? NSStackView else { return }
        // Keep the numeric field editor and stepper tracking alive across commits.
        for (existing, replacement) in zip(current.arrangedSubviews, next.arrangedSubviews) {
            guard let control = existing as? NSControl, let value = replacement as? NSControl
            else { continue }
            if control.doubleValue != value.doubleValue {
                control.doubleValue = value.doubleValue
            }
            control.isEnabled = value.isEnabled
        }
    }

    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSView, context: Context) -> CGSize? {
        let size = (fullHeight ? view : nsView).fittingSize
        let width = proposal.width.flatMap { $0.isFinite ? $0 : nil } ?? size.width
        let height = proposal.height.flatMap { $0.isFinite ? $0 : nil } ?? size.height
        return CGSize(width: max(0, fullWidth ? width : min(width, size.width)),
                      height: max(0, fullHeight ? height : size.height))
    }
}
