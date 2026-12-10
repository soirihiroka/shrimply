import AppKit
import QuartzCore
import SwiftUI

@MainActor
final class SearchPane: NSView {
    private let list = NSView()
    private let fade = CAGradientLayer()
    private let fadeHeight: CGFloat
    private let searchControl: NSView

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
        toolbar.detachesHiddenViews = false
        toolbar.spacing = 6
        toolbar.edgeInsets = NSEdgeInsets(top: 0, left: 6, bottom: 0, right: 6)
        let topInset: CGFloat = 8
        let toolbarHeight = toolbar.fittingSize.height
        let headerHeight = topInset + toolbarHeight
        // Let the transition reach just past the capsule's lower edge.
        fadeHeight = headerHeight + toolbarHeight / 2
        self.searchControl = searchControl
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
            toolbar.topAnchor.constraint(equalTo: topAnchor, constant: topInset),
            toolbar.heightAnchor.constraint(equalToConstant: toolbarHeight),
        ])
    }

    required init?(coder: NSCoder) { fatalError("SearchPane requires AppKit controls") }

    func showSearch(_ show: Bool) {
        searchControl.isHidden = !show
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
private struct MediaTabs: View {
    private enum Destination: Hashable { case files, search }

    private let pane: SearchPane
    private let search: NSSearchField
    private let filesLabel: String
    @State private var destination: Destination

    init(pane: SearchPane, search: NSSearchField, filesLabel: String) {
        self.pane = pane
        self.search = search
        self.filesLabel = filesLabel
        _destination = State(initialValue: search.tag == 0 ? .files : .search)
    }

    var body: some View {
        TabView(selection: $destination) {
            Tab(filesLabel, systemImage: "folder", value: .files) {
                MediaTabMount(pane: pane, search: search, selected: destination == .files, searching: false)
            }
            Tab(value: .search, role: .search) {
                MediaTabMount(pane: pane, search: search, selected: destination == .search, searching: true)
            }
        }
        .tabViewStyle(.grouped)
        .onChange(of: destination) {
            search.tag = destination == .search ? 1 : 0
            if destination == .files {
                search.abortEditing()
                search.stringValue = ""
            }
            search.sendAction(search.action, to: search.target)
        }
    }
}

@MainActor
private struct MediaTabMount: NSViewRepresentable {
    let pane: SearchPane
    let search: NSSearchField
    let selected: Bool
    let searching: Bool

    func makeNSView(context: Context) -> NSView { NSView() }

    func updateNSView(_ host: NSView, context: Context) {
        // Both tabs use the same file list and its existing selection and drag targets.
        guard selected, pane.superview !== host else { return }
        pane.removeFromSuperview()
        pane.frame = host.bounds
        pane.autoresizingMask = [.width, .height]
        pane.showSearch(searching)
        host.addSubview(pane)
        if searching {
            Task { @MainActor in
                guard pane.superview === host else { return }
                host.window?.makeFirstResponder(search)
            }
        }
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
@_cdecl("shrimply_media_tabs")
public func makeMediaTabs(
    _ scrollPointer: UnsafeRawPointer, _ searchPointer: UnsafeRawPointer,
    _ addPointer: UnsafeRawPointer, _ filesLabel: UnsafeRawPointer
) -> UnsafeMutableRawPointer {
    let scroll = Unmanaged<NSScrollView>.fromOpaque(scrollPointer).takeUnretainedValue()
    let search = Unmanaged<NSSearchField>.fromOpaque(searchPointer).takeUnretainedValue()
    let add = Unmanaged<NSButton>.fromOpaque(addPointer).takeUnretainedValue()
    let label = Unmanaged<NSString>.fromOpaque(filesLabel).takeUnretainedValue() as String
    let pane = SearchPane(scroll: scroll, search: search, add: add)
    let host = NSHostingView(rootView: MediaTabs(pane: pane, search: search, filesLabel: label))
    host.sizingOptions = []
    return Unmanaged.passRetained(host).toOpaque()
}
