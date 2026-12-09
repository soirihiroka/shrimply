import AppKit

@MainActor
final class SearchPane: NSView {
    private var splitController: NSSplitViewController?

    init(scroll: NSScrollView, search: NSSearchField, add: NSButton? = nil) {
        super.init(frame: .zero)
        add?.isBordered = true
        let searchControl: NSView
        if add == nil { search.controlSize = .large }
        if #available(macOS 26.0, *) {
            let glass = NSGlassEffectView()
            let searchRow = NSStackView(views: [search])
            searchRow.distribution = .fill
            searchRow.alignment = .centerY
            searchRow.edgeInsets = NSEdgeInsets(top: 0, left: 4, bottom: 0, right: 4)
            search.drawsBackground = false
            glass.contentView = searchRow
            let height = add?.fittingSize.height ?? search.intrinsicContentSize.height
            glass.cornerRadius = height / 2
            if add == nil {
                glass.heightAnchor.constraint(equalToConstant: height).isActive = true
            }
            searchControl = glass
            add?.bezelStyle = .glass
            add?.borderShape = .capsule
        } else {
            searchControl = search
            add?.bezelStyle = .push
        }
        searchControl.setContentHuggingPriority(.defaultLow, for: .horizontal)
        searchControl.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let toolbar = NSStackView(views: [searchControl] + (add.map { [$0] } ?? []))
        toolbar.distribution = .fill
        toolbar.alignment = .centerY
        toolbar.spacing = 8
        let inset: CGFloat = add == nil ? 12 : 8
        toolbar.edgeInsets = NSEdgeInsets(top: add == nil ? 14 : 6, left: inset, bottom: 6, right: inset)
        if let add {
            searchControl.heightAnchor.constraint(equalTo: add.heightAnchor).isActive = true
        }

        let content: NSView
        if #available(macOS 26.0, *) {
            let list = NSViewController()
            list.view = scroll
            let split = NSSplitViewController()
            let item = NSSplitViewItem(viewController: list)
            let accessory = NSSplitViewItemAccessoryViewController()
            let header = NSView(frame: NSRect(origin: .zero, size: toolbar.fittingSize))
            toolbar.translatesAutoresizingMaskIntoConstraints = false
            header.addSubview(toolbar)
            NSLayoutConstraint.activate([
                toolbar.leadingAnchor.constraint(equalTo: header.leadingAnchor),
                toolbar.trailingAnchor.constraint(equalTo: header.trailingAnchor),
                toolbar.topAnchor.constraint(equalTo: header.topAnchor),
                toolbar.bottomAnchor.constraint(equalTo: header.bottomAnchor),
            ])
            accessory.view = header
            if #available(macOS 26.1, *) {
                accessory.preferredScrollEdgeEffectStyle = .soft
            }
            split.addSplitViewItem(item)
            item.addTopAlignedAccessoryViewController(accessory)
            scroll.automaticallyAdjustsContentInsets = true
            splitController = split
            content = split.view
        } else {
            let stack = NSStackView(views: [toolbar, scroll])
            stack.orientation = .vertical
            stack.alignment = .leading
            stack.spacing = 0
            toolbar.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
            scroll.widthAnchor.constraint(equalTo: stack.widthAnchor).isActive = true
            content = stack
        }
        content.translatesAutoresizingMaskIntoConstraints = false
        addSubview(content)
        NSLayoutConstraint.activate([
            content.leadingAnchor.constraint(equalTo: leadingAnchor),
            content.trailingAnchor.constraint(equalTo: trailingAnchor),
            content.topAnchor.constraint(equalTo: topAnchor),
            content.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
    }

    required init?(coder: NSCoder) { fatalError("SearchPane requires AppKit controls") }
}

@MainActor
@_cdecl("shrimply_search_pane")
public func makeSearchPane(
    _ scrollPointer: UnsafeRawPointer, _ searchPointer: UnsafeRawPointer, _ addPointer: UnsafeRawPointer?
) -> UnsafeMutableRawPointer {
    let scroll = Unmanaged<NSScrollView>.fromOpaque(scrollPointer).takeUnretainedValue()
    let search = Unmanaged<NSSearchField>.fromOpaque(searchPointer).takeUnretainedValue()
    let add = addPointer.map { Unmanaged<NSButton>.fromOpaque($0).takeUnretainedValue() }
    return Unmanaged.passRetained(SearchPane(scroll: scroll, search: search, add: add)).toOpaque()
}
