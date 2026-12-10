import AppKit
import QuartzCore
import SwiftUI

@MainActor
final class SearchPane: NSView {
    private let list = NSView()
    private let fade = CAGradientLayer()
    private let fadeHeight: CGFloat

    init(scroll: NSScrollView, search: NSSearchField, add: NSButton? = nil) {
        search.controlSize = .large
        let searchControl: NSView
        if #available(macOS 26.0, *) {
            let height = max(add?.fittingSize.height ?? 0, search.fittingSize.height)
            let icon = NSImageView(image: NSImage(systemSymbolName: "magnifyingglass", accessibilityDescription: nil)!)
            icon.contentTintColor = .secondaryLabelColor
            icon.addGestureRecognizer(NSClickGestureRecognizer(target: search, action: #selector(NSTextField.selectText(_:))))
            icon.setContentHuggingPriority(.required, for: .horizontal)
            icon.setContentCompressionResistancePriority(.required, for: .horizontal)
            let searchRow = NSStackView(views: [icon, search])
            searchRow.distribution = .fill
            searchRow.alignment = .centerY
            searchRow.spacing = 6
            searchRow.edgeInsets = NSEdgeInsets(top: 0, left: 8, bottom: 0, right: 8)
            (search.cell as? NSSearchFieldCell)?.searchButtonCell = nil
            search.setContentHuggingPriority(.defaultLow, for: .horizontal)
            search.isBezeled = false
            search.drawsBackground = false
            let glass = NSHostingView(rootView: AppKitControl(view: searchRow, fullWidth: true)
                .frame(maxWidth: .infinity)
                .frame(height: height)
                .glassEffect(.regular.interactive(), in: .capsule))
            glass.sizingOptions = []
            glass.heightAnchor.constraint(equalToConstant: height).isActive = true
            searchControl = glass
        } else {
            searchControl = search
        }
        if let add {
            add.isBordered = true
            if #available(macOS 26.0, *) {
                add.bezelStyle = .glass
                add.borderShape = .capsule
            } else {
                add.bezelStyle = .push
            }
        }
        searchControl.setContentHuggingPriority(.defaultLow, for: .horizontal)
        searchControl.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let toolbar = NSStackView(views: [searchControl] + (add.map { [$0] } ?? []))
        toolbar.distribution = .fill
        toolbar.alignment = .centerY
        toolbar.spacing = 6
        toolbar.edgeInsets = NSEdgeInsets(top: 8, left: 6, bottom: 0, right: 6)
        let headerHeight = toolbar.fittingSize.height
        // Let the transition reach just past the capsule's lower edge.
        fadeHeight = headerHeight + (headerHeight - toolbar.edgeInsets.top) / 2
        super.init(frame: .zero)

        // AppKit starts the document and its scroller below the header. The clip
        // view still spans the pane so rows can scroll through the fading edge.
        scroll.automaticallyAdjustsContentInsets = false
        var insets = scroll.contentInsets
        insets.top = headerHeight
        scroll.contentInsets = insets
        list.wantsLayer = true
        fade.startPoint = CGPoint(x: 0.5, y: 1)
        fade.endPoint = CGPoint(x: 0.5, y: 0)
        fade.colors = [NSColor.clear.cgColor, NSColor.black.cgColor, NSColor.black.cgColor]
        list.layer?.mask = fade

        list.addSubview(scroll)
        addSubview(list)
        addSubview(toolbar)
        for view in [scroll, list, toolbar] {
            view.translatesAutoresizingMaskIntoConstraints = false
        }
        NSLayoutConstraint.activate([
            scroll.leadingAnchor.constraint(equalTo: list.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: list.trailingAnchor),
            scroll.topAnchor.constraint(equalTo: list.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: list.bottomAnchor),
            list.leadingAnchor.constraint(equalTo: leadingAnchor),
            list.trailingAnchor.constraint(equalTo: trailingAnchor),
            list.topAnchor.constraint(equalTo: topAnchor),
            list.bottomAnchor.constraint(equalTo: bottomAnchor),
            toolbar.leadingAnchor.constraint(equalTo: leadingAnchor),
            toolbar.trailingAnchor.constraint(equalTo: trailingAnchor),
            toolbar.topAnchor.constraint(equalTo: topAnchor),
            toolbar.heightAnchor.constraint(equalToConstant: headerHeight),
        ])
    }

    required init?(coder: NSCoder) { fatalError("SearchPane requires AppKit controls") }

    override func layout() {
        super.layout()
        guard bounds.height > 0 else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        fade.frame = bounds
        fade.locations = [0, NSNumber(value: min(fadeHeight / bounds.height, 1)), 1]
        CATransaction.commit()
    }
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
