import AppKit
import QuartzCore
import SwiftUI

@MainActor
final class SearchPane: NSView {
    private let list = NSView()
    private let fade = CAGradientLayer()
    private let fadeHeight: CGFloat
    private let search: NSSearchField
    private let searchControl: NSView
    private let openButton: NSButton?
    private let spacer: NSView?

    init(scroll: NSScrollView, search: NSSearchField, add: NSButton? = nil, closeLabel: String? = nil) {
        self.search = search
        let openButton = add.map { _ in
            NSButton(image: NSImage(systemSymbolName: "magnifyingglass", accessibilityDescription: search.placeholderString)!, target: nil, action: nil)
        }
        self.openButton = openButton
        let spacer = openButton.map { _ in NSView() }
        self.spacer = spacer
        let closeButton = closeLabel.map { label in
            let button = NSButton(image: NSImage(systemSymbolName: "xmark", accessibilityDescription: label)!, target: nil, action: nil)
            button.isBordered = false
            button.toolTip = label
            return button
        }
        search.controlSize = .large
        let searchControl: NSView
        if #available(macOS 26.0, *) {
            let height = max(add?.fittingSize.height ?? 0, search.fittingSize.height)
            let leading: NSView
            if let closeButton {
                leading = closeButton
            } else {
                let icon = NSImageView(image: NSImage(systemSymbolName: "magnifyingglass", accessibilityDescription: nil)!)
                icon.contentTintColor = .secondaryLabelColor
                icon.addGestureRecognizer(NSClickGestureRecognizer(target: search, action: #selector(NSTextField.selectText(_:))))
                leading = icon
            }
            leading.setContentHuggingPriority(.required, for: .horizontal)
            leading.setContentCompressionResistancePriority(.required, for: .horizontal)
            let searchRow = NSStackView(views: [leading, search])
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
        } else if let closeButton {
            let row = NSStackView(views: [closeButton, search])
            row.distribution = .fill
            row.alignment = .centerY
            searchControl = row
        } else {
            searchControl = search
        }
        for button in [openButton, add].compactMap({ $0 }) {
            button.isBordered = true
            if #available(macOS 26.0, *) {
                button.bezelStyle = .glass
                button.borderShape = .capsule
            } else {
                button.bezelStyle = .push
            }
        }
        searchControl.setContentHuggingPriority(.defaultLow, for: .horizontal)
        searchControl.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let controls: [NSView?] = [spacer, searchControl, openButton, add]
        let toolbar = NSStackView(views: controls.compactMap { $0 })
        toolbar.distribution = .fill
        toolbar.alignment = .centerY
        toolbar.detachesHiddenViews = true
        if let openButton, let add {
            let size = add.fittingSize
            openButton.widthAnchor.constraint(equalToConstant: size.width).isActive = true
            openButton.heightAnchor.constraint(equalToConstant: size.height).isActive = true
        }
        toolbar.spacing = 6
        toolbar.edgeInsets = NSEdgeInsets(top: 0, left: 6, bottom: 0, right: 6)
        let topInset: CGFloat = 8
        let toolbarHeight = toolbar.fittingSize.height
        let headerHeight = topInset + toolbarHeight
        // Let the transition reach just past the capsule's lower edge.
        fadeHeight = headerHeight + toolbarHeight / 2
        self.searchControl = searchControl
        super.init(frame: .zero)
        openButton?.toolTip = search.placeholderString
        openButton?.target = self
        openButton?.action = #selector(openSearch)
        closeButton?.target = self
        closeButton?.action = #selector(closeSearch)
        showSearch(openButton == nil || search.tag != 0)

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
            toolbar.topAnchor.constraint(equalTo: topAnchor, constant: topInset),
            toolbar.heightAnchor.constraint(equalToConstant: toolbarHeight),
        ])
    }

    required init?(coder: NSCoder) { fatalError("SearchPane requires AppKit controls") }

    private func showSearch(_ show: Bool) {
        searchControl.isHidden = !show
        spacer?.isHidden = show
        openButton?.isHidden = show
    }

    @objc private func openSearch() {
        showSearch(true)
        search.tag = 1
        search.sendAction(search.action, to: search.target)
        layoutSubtreeIfNeeded()
        window?.makeFirstResponder(search)
    }

    @objc private func closeSearch() {
        search.abortEditing()
        search.stringValue = ""
        search.tag = 0
        search.sendAction(search.action, to: search.target)
        showSearch(false)
    }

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
    _ scrollPointer: UnsafeRawPointer, _ searchPointer: UnsafeRawPointer
) -> UnsafeMutableRawPointer {
    let scroll = Unmanaged<NSScrollView>.fromOpaque(scrollPointer).takeUnretainedValue()
    let search = Unmanaged<NSSearchField>.fromOpaque(searchPointer).takeUnretainedValue()
    return Unmanaged.passRetained(SearchPane(scroll: scroll, search: search)).toOpaque()
}

@MainActor
@_cdecl("shrimply_media_pane")
public func makeMediaPane(
    _ scrollPointer: UnsafeRawPointer, _ searchPointer: UnsafeRawPointer,
    _ addPointer: UnsafeRawPointer, _ closeLabel: UnsafeRawPointer
) -> UnsafeMutableRawPointer {
    let scroll = Unmanaged<NSScrollView>.fromOpaque(scrollPointer).takeUnretainedValue()
    let search = Unmanaged<NSSearchField>.fromOpaque(searchPointer).takeUnretainedValue()
    let add = Unmanaged<NSButton>.fromOpaque(addPointer).takeUnretainedValue()
    let label = Unmanaged<NSString>.fromOpaque(closeLabel).takeUnretainedValue() as String
    return Unmanaged.passRetained(SearchPane(scroll: scroll, search: search, add: add, closeLabel: label)).toOpaque()
}
