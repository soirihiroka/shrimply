import AppKit

@MainActor
private final class RevealFileButton: NSButton {
    private let path: String

    init(title: String, path: String) {
        self.path = path
        super.init(frame: .zero)
        self.title = title
        bezelStyle = .push
        controlSize = .small
        target = self
        action = #selector(reveal)
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
    }

    required init?(coder: NSCoder) { fatalError("RevealFileButton requires a file path") }

    @objc private func reveal() {
        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
    }
}

@MainActor
@_cdecl("shrimply_info_group")
public func makeInfoGroup(_ rowsPointer: UnsafeRawPointer) -> UnsafeMutableRawPointer {
    let rows = Unmanaged<NSArray>.fromOpaque(rowsPointer).takeUnretainedValue() as! [[String]]
    let column = NSStackView()
    column.orientation = .vertical
    column.alignment = .leading
    column.spacing = 0
    column.edgeInsets = NSEdgeInsets(top: 2, left: 12, bottom: 2, right: 12)

    for (index, data) in rows.enumerated() {
        if index > 0 {
            let divider = NSBox()
            divider.boxType = .separator
            column.addArrangedSubview(divider)
            divider.trailingAnchor.constraint(equalTo: column.trailingAnchor, constant: -column.edgeInsets.right).isActive = true
        }
        let label = NSTextField(wrappingLabelWithString: data[0])
        label.isSelectable = false
        let value = NSTextField(wrappingLabelWithString: data[1])
        value.isSelectable = true
        value.textColor = .secondaryLabelColor
        let row: NSStackView
        if let reveal = data.dropFirst(2).first {
            let button = RevealFileButton(title: reveal, path: data[1])
            let title = NSStackView(views: [label, button])
            title.distribution = .fill
            title.alignment = .centerY
            label.setContentHuggingPriority(.defaultLow, for: .horizontal)
            row = NSStackView(views: [title, value])
            row.orientation = .vertical
            row.alignment = .leading
            title.trailingAnchor.constraint(equalTo: row.trailingAnchor).isActive = true
        } else {
            row = NSStackView(views: [label, value])
            // Match the inline and multiline treatment of the GTK information rows.
            if data[1].count <= 24 && !data[1].contains("\n") {
                row.distribution = .fill
                row.alignment = .firstBaseline
                value.alignment = .right
                value.setContentHuggingPriority(.defaultLow, for: .horizontal)
            } else {
                row.orientation = .vertical
                row.alignment = .leading
            }
        }
        row.spacing = row.orientation == .vertical ? 3 : 12
        row.edgeInsets = NSEdgeInsets(top: 8, left: 0, bottom: 8, right: 0)
        if row.orientation == .vertical {
            value.trailingAnchor.constraint(equalTo: row.trailingAnchor).isActive = true
        }
        column.addArrangedSubview(row)
        row.trailingAnchor.constraint(equalTo: column.trailingAnchor, constant: -column.edgeInsets.right).isActive = true
    }

    let group = NSBox()
    group.boxType = .custom
    group.borderWidth = 0
    group.cornerRadius = 10
    group.fillColor = NSColor(name: nil) { appearance in
        let dark = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
        return NSColor(white: dark ? 1 : 0, alpha: dark ? 0.08 : 0.045)
    }
    group.contentViewMargins = .zero
    group.contentView = column
    return Unmanaged.passRetained(group).toOpaque()
}
