import AppKit
import SwiftUI

private struct AboutContent: Decodable {
    struct Destination: Decodable {
        let label: String
        let url: URL
    }

    struct Credit: Decodable {
        let heading: String
        let entries: String
    }

    let title: String
    let name: String
    let description: String
    let version: String
    let versionLabel: String
    let buildLabel: String
    let creditsButton: String
    let creditsTitle: String
    let done: String
    let links: [Destination]
    let credits: [Credit]
    let creditLinks: [Destination]
}

@MainActor private var aboutWindow: NSWindow?

@MainActor
@_cdecl("shrimply_show_about")
public func showAbout(_ document: UnsafePointer<CChar>) {
    if let window = aboutWindow {
        window.makeKeyAndOrderFront(nil)
        return
    }

    let data = Data(String(cString: document).utf8)
    let content = try! JSONDecoder().decode(AboutContent.self, from: data)
    let host = NSHostingView(rootView: AboutView(content: content))
    let frame = NSRect(origin: .zero, size: host.fittingSize)
    host.frame = frame
    host.autoresizingMask = [.width, .height]
    let background: NSView
    if #available(macOS 26.0, *) {
        let glass = NSGlassEffectView(frame: frame)
        glass.style = .clear
        glass.tintColor = .windowBackgroundColor.withAlphaComponent(0.5)
        glass.contentView = host
        background = glass
    } else {
        let visual = NSVisualEffectView(frame: frame)
        visual.material = .underWindowBackground
        visual.blendingMode = .behindWindow
        visual.addSubview(host)
        background = visual
    }
    let window = makeWindow(.about, title: content.title, size: frame.size, minimum: .zero)
    window.contentView = background
    window.center()
    aboutWindow = window
    window.makeKeyAndOrderFront(nil)
}

private struct AboutView: View {
    let content: AboutContent
    @State private var showsCredits = false
    @Environment(\.openURL) private var openURL

    var body: some View {
        VStack(spacing: 14) {
            if let icon = NSApplication.shared.applicationIconImage {
                Image(nsImage: icon)
                    .resizable()
                    .scaledToFit()
                    .frame(width: 112, height: 112)
            }
            VStack(spacing: 6) {
                Text(content.name).font(.title.bold())
                Text(content.description).foregroundStyle(.secondary)
            }
            Grid(horizontalSpacing: 10, verticalSpacing: 4) {
                let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString")
                    as? String ?? content.version
                metadata(content.versionLabel, version)
                if let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String {
                    metadata(content.buildLabel, build)
                }
            }
            HStack {
                destinations(content.links)
                Button(content.creditsButton) { showsCredits = true }
            }
        }
        .multilineTextAlignment(.center)
        .padding(.horizontal, 28)
        .padding(.top, 40)
        .padding(.bottom, 28)
        .frame(width: 348)
        .fixedSize(horizontal: false, vertical: true)
        .sheet(isPresented: $showsCredits) {
            VStack(alignment: .leading, spacing: 14) {
                Text(content.creditsTitle).font(.headline)
                ForEach(content.credits, id: \.heading) { credit in
                    VStack(alignment: .leading, spacing: 4) {
                        Text(credit.heading).fontWeight(.medium)
                        Text(credit.entries).foregroundStyle(.secondary)
                    }
                }
                HStack {
                    destinations(content.creditLinks)
                    Spacer()
                    Button(content.done) { showsCredits = false }
                        .keyboardShortcut(.defaultAction)
                }
            }
            .padding(24)
        }
    }

    private func metadata(_ label: String, _ value: String) -> some View {
        GridRow {
            Text(label).foregroundStyle(.secondary).gridColumnAlignment(.trailing)
            Text(value).monospaced().textSelection(.enabled).gridColumnAlignment(.leading)
        }
    }

    private func destinations(_ links: [AboutContent.Destination]) -> some View {
        ForEach(links, id: \.url) { link in
            Button(link.label) { openURL(link.url) }
        }
    }
}
