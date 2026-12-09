import AppKit
import SwiftUI

@MainActor
private final class SettingsContent: NSView {
    static let sidebarFraction: CGFloat = 0.30
    weak var search: NSSearchField?

    override func draw(_ dirtyRect: NSRect) {
        let background = NSColor.textBackgroundColor
        background.setFill()
        dirtyRect.fill()
        var sidebar = bounds
        sidebar.size.width *= Self.sidebarFraction
        let sidebarBackground = background.blended(withFraction: 0.08, of: .labelColor)
            ?? .underPageBackgroundColor
        sidebarBackground.setFill()
        sidebar.intersection(dirtyRect).fill()
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if event.modifierFlags.intersection([.command, .control, .option, .shift]) == .command,
           event.charactersIgnoringModifiers == "f", let search,
           window?.makeFirstResponder(search) == true {
            return true
        }
        return super.performKeyEquivalent(with: event)
    }
}

@MainActor
@_cdecl("shrimply_settings_layout")
public func layoutSettings(
    _ windowPointer: UnsafeRawPointer, _ navigationPointer: UnsafeRawPointer,
    _ formPointer: UnsafeRawPointer, _ searchPointer: UnsafeRawPointer, _ donePointer: UnsafeRawPointer,
    _ resetPointer: UnsafeRawPointer?
) {
    let window = Unmanaged<NSWindow>.fromOpaque(windowPointer).takeUnretainedValue()
    let navigation = Unmanaged<NSScrollView>.fromOpaque(navigationPointer).takeUnretainedValue()
    let form = Unmanaged<NSView>.fromOpaque(formPointer).takeUnretainedValue()
    let search = Unmanaged<NSSearchField>.fromOpaque(searchPointer).takeUnretainedValue()
    let done = Unmanaged<NSButton>.fromOpaque(donePointer).takeUnretainedValue()
    let reset = resetPointer.map { Unmanaged<NSButton>.fromOpaque($0).takeUnretainedValue() }
    let bounds = window.contentView!.bounds
    let content = SettingsContent(frame: bounds)
    content.search = search
    let sidebar = SearchPane(scroll: navigation, search: search)
    let footer = NSView()
    let footerLine = NSBox()
    footerLine.boxType = .separator
    let actions = NSStackView(views: [reset, done].compactMap { $0 })
    actions.orientation = .horizontal
    actions.alignment = .centerY
    actions.spacing = 8

    for view in [sidebar, form, footer] {
        view.translatesAutoresizingMaskIntoConstraints = false
        content.addSubview(view)
    }
    for view in [footerLine, actions] {
        view.translatesAutoresizingMaskIntoConstraints = false
        footer.addSubview(view)
    }

    navigation.borderType = .noBorder
    reset?.controlSize = .large
    done.controlSize = .large
    done.setButtonType(.momentaryPushIn)
    done.bezelColor = .controlAccentColor
    if #available(macOS 26.0, *) {
        done.borderShape = .roundedRectangle
    }
    window.contentView = content
    window.defaultButtonCell = done.cell as? NSButtonCell
    done.keyEquivalent = "\r"
    NSLayoutConstraint.activate([
        // AppKit fits a sheet to its content when attaching it to the parent window.
        content.widthAnchor.constraint(equalToConstant: bounds.width),
        content.heightAnchor.constraint(equalToConstant: bounds.height),
        sidebar.leadingAnchor.constraint(equalTo: content.leadingAnchor),
        sidebar.widthAnchor.constraint(equalTo: content.widthAnchor, multiplier: SettingsContent.sidebarFraction),
        sidebar.topAnchor.constraint(equalTo: content.topAnchor),
        sidebar.bottomAnchor.constraint(equalTo: content.bottomAnchor),
        form.leadingAnchor.constraint(equalTo: sidebar.trailingAnchor),
        form.trailingAnchor.constraint(equalTo: content.trailingAnchor),
        form.topAnchor.constraint(equalTo: content.topAnchor),
        form.bottomAnchor.constraint(equalTo: footer.topAnchor),
        footer.leadingAnchor.constraint(equalTo: form.leadingAnchor),
        footer.trailingAnchor.constraint(equalTo: content.trailingAnchor),
        footer.bottomAnchor.constraint(equalTo: content.bottomAnchor),
        footer.heightAnchor.constraint(equalToConstant: 64),
        footerLine.leadingAnchor.constraint(equalTo: footer.leadingAnchor),
        footerLine.trailingAnchor.constraint(equalTo: footer.trailingAnchor),
        footerLine.topAnchor.constraint(equalTo: footer.topAnchor),
        footerLine.heightAnchor.constraint(equalToConstant: 1),
        actions.trailingAnchor.constraint(equalTo: footer.trailingAnchor, constant: -20),
        actions.centerYAnchor.constraint(equalTo: footer.centerYAnchor),
        done.widthAnchor.constraint(greaterThanOrEqualToConstant: 80),
    ])
}

@MainActor
@_cdecl("shrimply_settings_form_create")
public func createSettingsForm() -> UnsafeMutableRawPointer {
    let host = NSHostingView(rootView: SettingsForm())
    host.sizingOptions = []
    return Unmanaged.passRetained(host).toOpaque()
}

@MainActor
@_cdecl("shrimply_project_info")
public func makeProjectInfo(_ rowsPointer: UnsafeRawPointer) -> UnsafeMutableRawPointer {
    let rows = Unmanaged<NSArray>.fromOpaque(rowsPointer).takeUnretainedValue() as! [[String]]
    let view = NSHostingView(rootView: Form {
        Section {
            ForEach(rows.indices, id: \.self) { index in
                LabeledContent(rows[index][0]) {
                    Text(rows[index][1])
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.trailing)
                        .fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled)
                }
            }
        }
    }
    .formStyle(.grouped)
    .scrollContentBackground(.hidden))
    view.sizingOptions = []
    return Unmanaged.passRetained(view).toOpaque()
}

@MainActor
@_cdecl("shrimply_settings_form_update")
public func updateSettingsForm(
    _ host: UnsafeRawPointer, _ page: UnsafeRawPointer, _ sections: UnsafeRawPointer, _ section: Int,
    _ row: Int, _ scrollRequest: UInt64
) {
    let view = settingsHost(host)
    view.rootView = SettingsForm(
        page: Unmanaged<NSString>.fromOpaque(page).takeUnretainedValue() as String,
        sections: Unmanaged<NSArray>.fromOpaque(sections).takeUnretainedValue() as? [[Any]] ?? [],
        targetSection: section,
        targetRow: row,
        scrollRequest: scrollRequest,
        editor: view.rootView.editor
    )
}

@MainActor
private func settingsHost(_ host: UnsafeRawPointer) -> NSHostingView<SettingsForm> {
    Unmanaged<NSHostingView<SettingsForm>>.fromOpaque(host).takeUnretainedValue()
}

@MainActor
@_cdecl("shrimply_settings_server_config")
public func updateServerConfig(
    _ host: UnsafeRawPointer, _ owner: UnsafeRawPointer, _ title: UnsafeRawPointer?,
    _ sections: UnsafeRawPointer, _ closeLabel: UnsafeRawPointer
) {
    let editor = settingsHost(host).rootView.editor
    editor.owner = Unmanaged<NSObject>.fromOpaque(owner).takeUnretainedValue()
    editor.serverConfig = title.map {
        SettingsEditor.ServerConfig(
            title: Unmanaged<NSString>.fromOpaque($0).takeUnretainedValue() as String,
            sections: Unmanaged<NSArray>.fromOpaque(sections).takeUnretainedValue() as? [[Any]] ?? [],
            closeLabel: Unmanaged<NSString>.fromOpaque(closeLabel).takeUnretainedValue() as String
        )
    }
}

@MainActor
@_cdecl("shrimply_settings_editor_show")
public func showSettingsEditor(_ host: UnsafeRawPointer, _ owner: UnsafeRawPointer, _ document: UnsafeRawPointer) {
    let editor = settingsHost(host).rootView.editor
    let json = Unmanaged<NSString>.fromOpaque(document).takeUnretainedValue() as String
    let decoder = JSONDecoder()
    decoder.keyDecodingStrategy = .convertFromSnakeCase
    editor.owner = Unmanaged<NSObject>.fromOpaque(owner).takeUnretainedValue()
    editor.pending = false
    editor.message = nil
    editor.discovery = nil
    editor.form = try! decoder.decode(SettingsEditor.Form.self, from: Data(json.utf8))
}

@MainActor
@_cdecl("shrimply_settings_editor_discovery")
public func updateSettingsDiscovery(_ host: UnsafeRawPointer, _ document: UnsafeRawPointer) {
    let editor = settingsHost(host).rootView.editor
    guard editor.form?.discovery != nil else { return }
    let json = Unmanaged<NSString>.fromOpaque(document).takeUnretainedValue() as String
    let result = try! JSONDecoder().decode(SettingsEditor.Discovery?.self, from: Data(json.utf8))
    if result != editor.discovery {
        editor.discovery = result
    }
}

@MainActor
@_cdecl("shrimply_settings_editor_status")
public func updateSettingsEditor(_ host: UnsafeRawPointer, _ pending: Bool, _ message: UnsafeRawPointer?) {
    let editor = settingsHost(host).rootView.editor
    editor.pending = pending
    editor.message = message.map { Unmanaged<NSString>.fromOpaque($0).takeUnretainedValue() as String }
    if message == nil {
        editor.form = nil
    }
}

@MainActor
@_cdecl("shrimply_settings_list_controls")
public func makeListControls(
    _ owner: UnsafeRawPointer, _ descriptions: UnsafeRawPointer, _ detailSymbol: UnsafeRawPointer
) -> UnsafeMutableRawPointer {
    let target = Unmanaged<AnyObject>.fromOpaque(owner).takeUnretainedValue()
    let labels = Unmanaged<NSArray>.fromOpaque(descriptions).takeUnretainedValue() as! [String]
    let symbol = Unmanaged<NSString>.fromOpaque(detailSymbol).takeUnretainedValue() as String
    let images = [
        NSImage(named: NSImage.addTemplateName)!,
        NSImage(named: NSImage.removeTemplateName)!,
        NSImage(systemSymbolName: symbol, accessibilityDescription: labels[2])!,
    ]
    let buttons = zip(images, labels).enumerated().map { index, pair in
        let button = NSButton(image: pair.0, target: target, action: NSSelectorFromString("changeSettingsList:"))
        button.isBordered = false
        button.imagePosition = .imageOnly
        button.imageScaling = .scaleNone
        button.alignment = .center
        button.tag = index
        button.toolTip = pair.1
        button.setAccessibilityLabel(pair.1)
        return button
    }
    return Unmanaged.passRetained(buttons as NSArray).toOpaque()
}

@MainActor
@_cdecl("shrimply_settings_list_row")
public func makeSettingsListRow(
    _ labelsPointer: UnsafeRawPointer, _ buttonPointer: UnsafeRawPointer, _ trailing: Bool
) -> UnsafeMutableRawPointer {
    let labels = Unmanaged<NSView>.fromOpaque(labelsPointer).takeUnretainedValue()
    let button = Unmanaged<NSButton>.fromOpaque(buttonPointer).takeUnretainedValue()
    button.setContentHuggingPriority(.required, for: .horizontal)
    button.setContentCompressionResistancePriority(.required, for: .horizontal)
    let row = NSView()
    for view in [labels, button] {
        view.translatesAutoresizingMaskIntoConstraints = false
        row.addSubview(view)
    }
    let first: NSView = trailing ? labels : button
    let last: NSView = trailing ? button : labels
    NSLayoutConstraint.activate([
        first.leadingAnchor.constraint(equalTo: row.leadingAnchor),
        last.leadingAnchor.constraint(equalTo: first.trailingAnchor, constant: 6),
        last.trailingAnchor.constraint(equalTo: row.trailingAnchor),
        labels.topAnchor.constraint(equalTo: row.topAnchor),
        labels.bottomAnchor.constraint(equalTo: row.bottomAnchor),
        button.centerYAnchor.constraint(equalTo: row.centerYAnchor),
    ])
    return Unmanaged.passRetained(row).toOpaque()
}

@MainActor
private struct SettingsForm: View {
    private struct RowID: Hashable { let section: Int; let row: Int }
    var page = ""
    var sections: [[Any]] = []
    var targetSection = -1
    var targetRow = -1
    var scrollRequest: UInt64 = 0
    @ObservedObject var editor = SettingsEditor()

    private var hasLists: Bool {
        sections.contains { ($0.dropFirst().first as? [Any])?.first is NSScrollView }
    }

    var body: some View {
        editor.presentEditor(on: content, inServerConfig: false)
            .sheet(isPresented: Binding(
                get: { editor.serverConfig != nil },
                set: { if !$0 { editor.dismissServerConfig() } }
            )) {
                SettingsServerConfigSheet(editor: editor)
            }
    }

    var content: some View {
        ScrollViewReader { scroll in
            Group {
                if hasLists {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 24) {
                            groups
                        }
                        .padding(20)
                    }
                } else {
                    Form { groups }
                        .formStyle(.grouped)
                        .scrollContentBackground(.hidden)
                }
            }
            .onChange(of: scrollRequest, initial: true) {
                if targetSection >= 0 {
                    if targetRow >= 0 {
                        scroll.scrollTo(RowID(section: targetSection, row: targetRow), anchor: .center)
                    } else {
                        scroll.scrollTo(targetSection, anchor: .top)
                    }
                }
            }
        }
        .id(page)
    }

    private var groups: some View {
        ForEach(sections.indices, id: \.self) { index in
            let section = sections[index]
            if hasLists {
                VStack(alignment: .leading, spacing: 8) {
                    heading(section)
                        .font(.headline)
                    VStack(spacing: 0) {
                        rows(section, index: index)
                    }
                    .background(.fill.quaternary)
                    .clipShape(.rect(cornerRadius: 12))
                }
                .id(index)
            } else {
                Section {
                    rows(section, index: index)
                } header: {
                    heading(section)
                }
                .id(index)
            }
        }
    }

    @ViewBuilder
    private func heading(_ section: [Any]) -> some View {
        let parts = section.first as? [Any] ?? []
        let title = parts.first as? String ?? ""
        if let action = parts.dropFirst().first as? NSButton {
            HStack {
                Text(title)
                Spacer()
                AppKitControl(view: action, fullWidth: false)
                    .id(ObjectIdentifier(action))
            }
        } else if !title.isEmpty {
            Text(title)
        }
    }

    private func rows(_ section: [Any], index: Int) -> some View {
        ForEach(section.indices.dropFirst(), id: \.self) { row in
            let parts = section[row] as? [Any] ?? []
            let inset = hasLists && !(parts.first is NSScrollView)
            if hasLists && row > 1 {
                Divider()
            }
            SettingsRow(parts: parts)
                .id(RowID(section: index, row: row - 1))
                .padding(.horizontal, inset ? 10 : 0)
                .padding(.vertical, inset ? 8 : 0)
        }
    }
}

private struct SettingsRow: View {
    let parts: [Any]

    var body: some View {
        if let list = parts.first as? NSScrollView {
            SettingsListRows(list: list, actions: parts[1] as! [NSButton])
                .id(ObjectIdentifier(list))
        } else {
            let title = parts.first as? String ?? ""
            let subtitle = parts.dropFirst().first as? String ?? ""
            HStack(alignment: .center, spacing: 12) {
                if title.isEmpty && subtitle.isEmpty {
                    Spacer()
                } else {
                    VStack(alignment: .leading, spacing: 2) {
                        if !title.isEmpty {
                            Text(title)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        if !subtitle.isEmpty {
                            Text(subtitle)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .fixedSize(horizontal: false, vertical: true)
                                .textSelection(.enabled)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                accessory
            }
        }
    }

    private var accessory: some View {
        HStack(alignment: .center, spacing: 8) {
            ForEach(parts.indices.dropFirst(2), id: \.self) { index in
                accessory(parts[index])
            }
        }
    }

    @ViewBuilder
    private func accessory(_ value: Any) -> some View {
        if let view = value as? NSView {
            let numberPicker = (view as? NSStackView)?.arrangedSubviews.last is NSStepper
            AppKitControl(view: view, fullWidth: false)
                .controlSize(view is NSSwitch ? .mini : .small)
                .disabled((view as? NSButton)?.isEnabled == false)
                .fixedSize(horizontal: false, vertical: true)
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

private struct SettingsListRows: View {
    let list: NSScrollView
    let actions: [NSButton]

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

@MainActor
private final class SettingsEditor: ObservableObject {
    struct ServerConfig {
        let title: String
        let sections: [[Any]]
        let closeLabel: String
    }

    struct Discovery: Decodable, Equatable {
        struct Server: Decodable, Equatable {
            let label: String
            let url: String
        }

        let message: String?
        let label: String?
        let servers: [Server]?
    }

    struct Form: Decodable, Identifiable {
        struct DiscoveryCommand: Decodable {
            let action: String
        }

        struct Field: Decodable {
            let label: String?
            let value: String
            let keyboard: String
        }

        let title: String
        let fields: [Field]
        let confirmLabel: String
        let cancelLabel: String
        let discovery: DiscoveryCommand?
        var id: String { title }
    }

    @Published var form: Form?
    @Published var serverConfig: ServerConfig?
    @Published var pending = false
    @Published var message: String?
    @Published var discovery: Discovery?
    weak var owner: NSObject?

    func dismissServerConfig() {
        _ = owner?.perform(NSSelectorFromString("dismissServerConfig"))
    }

    func presentEditor<Content: View>(on content: Content, inServerConfig: Bool) -> some View {
        content.sheet(item: Binding(
            get: { (self.serverConfig != nil) == inServerConfig ? self.form : nil },
            set: { self.form = $0 }
        ), onDismiss: {
            _ = self.owner?.perform(NSSelectorFromString("dismissSettingsEditor"))
        }) { form in
            SettingsEditorSheet(form: form, editor: self)
        }
    }
}

@MainActor
private struct SettingsServerConfigSheet: View {
    @ObservedObject var editor: SettingsEditor

    var body: some View {
        if let config = editor.serverConfig {
            editor.presentEditor(on: VStack(spacing: 0) {
                Text(config.title)
                    .font(.headline)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(20)
                SettingsForm(sections: config.sections, editor: editor).content
                Divider()
                Button(config.closeLabel, action: editor.dismissServerConfig)
                    .keyboardShortcut(.defaultAction)
                    .frame(maxWidth: .infinity, alignment: .trailing)
                    .padding(20)
            }, inServerConfig: true)
            .frame(width: 500, height: 430)
        }
    }
}

@MainActor
private struct SettingsEditorSheet: View {
    let form: SettingsEditor.Form
    @ObservedObject var editor: SettingsEditor
    @State private var values: [String]
    @FocusState private var focused: Int?

    init(form: SettingsEditor.Form, editor: SettingsEditor) {
        self.form = form
        self.editor = editor
        _values = State(initialValue: form.fields.map(\.value))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(form.title).font(.headline)
            if let message = editor.discovery?.message {
                Text(message).foregroundStyle(.secondary)
            }
            if let servers = editor.discovery?.servers, let label = editor.discovery?.label {
                Menu(label) {
                    ForEach(servers, id: \.url) { server in
                        Button(server.label) { values[0] = server.url }
                    }
                }
                .disabled(editor.pending)
            }
            ForEach(form.fields.indices, id: \.self) { index in
                let field = form.fields[index]
                Group {
                    if field.keyboard == "password" {
                        SecureField(field.label ?? "", text: $values[index])
                    } else {
                        TextField(field.label ?? "", text: $values[index])
                    }
                }
                .focused($focused, equals: index)
                .disabled(editor.pending)
            }
            .textFieldStyle(.roundedBorder)
            if let message = editor.message {
                Text(message)
                    .foregroundStyle(editor.pending ? Color.secondary : Color.red)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button(form.cancelLabel, role: .cancel) { editor.form = nil }
                    .keyboardShortcut(.cancelAction)
                Button(form.confirmLabel) {
                    _ = editor.owner?.perform(NSSelectorFromString("submitSettingsEditor:"), with: values as NSArray)
                }
                .keyboardShortcut(.defaultAction)
            }
            .disabled(editor.pending)
        }
        .padding(20)
        .frame(width: 380)
        .interactiveDismissDisabled(editor.pending)
        .onAppear { focused = form.fields.indices.first }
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
