import AppKit
import SwiftUI

public typealias ProjectSubmission = @convention(c) (
    UnsafeMutableRawPointer, UnsafePointer<CChar>, Int32, Int32, Int32, Int32
) -> UnsafePointer<CChar>?

@MainActor
@_cdecl("shrimply_show_project_creation")
public func showProjectCreation(
    _ parent: UnsafeRawPointer, _ document: UnsafePointer<CChar>,
    _ context: UnsafeMutableRawPointer, _ submit: ProjectSubmission
) {
    let decoder = JSONDecoder()
    decoder.keyDecodingStrategy = .convertFromSnakeCase
    let options = try! decoder.decode(CreationOptions.self, from: Data(String(cString: document).utf8))
    var liveContext: UnsafeMutableRawPointer? = context
    let form = ProjectCreationForm(options: options) { name, location, width, height, rate in
        guard let liveContext else { return nil }
        if let error = name.withCString({ submit(liveContext, $0, location, width, height, rate) }) {
            return String(cString: error)
        }
        NSApp.stopModal(withCode: .OK)
        return nil
    }
    let host = NSHostingView(rootView: form)
    let sheet = NSWindow(contentRect: NSRect(origin: .zero, size: host.fittingSize),
                         styleMask: [.titled], backing: .buffered, defer: false)
    sheet.isReleasedWhenClosed = false
    sheet.title = options.labels.title
    sheet.contentView = host
    let window = Unmanaged<NSWindow>.fromOpaque(parent).takeUnretainedValue()
    window.beginSheet(sheet)
    NSApp.runModal(for: sheet)
    liveContext = nil
    window.endSheet(sheet)
    sheet.orderOut(nil)
}

private struct CreationOptions: Decodable {
    struct Defaults: Decodable {
        let name: String
        let canvasWidth: Int32
        let canvasHeight: Int32
        let presetIndex, frameRateIndex: Int
    }

    struct Preset: Decodable {
        let label: String
        let canvasWidth: Int32
        let canvasHeight: Int32
        let frameRateIndex: Int
    }

    struct FrameRate: Decodable {
        let label: String
    }

    struct Labels: Decodable {
        let title, location, name, settings, preset, custom, width, height, frameRate, create, cancel: String
    }

    let defaults: Defaults
    let presets: [Preset]
    let frameRates: [FrameRate]
    let locations: [String]
    let minCanvasDimension, maxCanvasDimension: Int32
    let labels: Labels
}

private struct ProjectCreationForm: View {
    let options: CreationOptions
    let submit: (String, Int32, Int32, Int32, Int32) -> String?
    @State private var name: String
    @State private var width: String
    @State private var height: String
    @State private var preset: Int
    @State private var frameRate: Int
    @State private var location = 0
    @State private var error: String?

    init(options: CreationOptions, submit: @escaping (String, Int32, Int32, Int32, Int32) -> String?) {
        self.options = options
        self.submit = submit
        let defaults = options.defaults
        _name = State(initialValue: defaults.name)
        _width = State(initialValue: String(defaults.canvasWidth))
        _height = State(initialValue: String(defaults.canvasHeight))
        _preset = State(initialValue: defaults.presetIndex)
        _frameRate = State(initialValue: defaults.frameRateIndex)
    }

    var body: some View {
        let labels = options.labels
        VStack(spacing: 16) {
            Text(labels.title).font(.headline).frame(maxWidth: .infinity, alignment: .leading)
            Form {
                Section {
                    Picker(labels.location, selection: $location) {
                        ForEach(options.locations.indices, id: \.self) { index in
                            Text(options.locations[index]).tag(index)
                        }
                    }
                    TextField(labels.name, text: $name)
                }
                Section(labels.settings) {
                    Picker(labels.preset, selection: Binding(get: { preset }, set: selectPreset)) {
                        ForEach(options.presets.indices, id: \.self) { index in
                            Text(options.presets[index].label).tag(index)
                        }
                        Text(labels.custom).tag(options.presets.count)
                    }
                    dimension(labels.width, draft: $width)
                    dimension(labels.height, draft: $height)
                    Picker(labels.frameRate, selection: Binding(get: { frameRate }, set: {
                        frameRate = $0
                        preset = options.presets.count
                    })) {
                        ForEach(options.frameRates.indices, id: \.self) { index in
                            Text(options.frameRates[index].label).tag(index)
                        }
                    }
                }
            }
            .formStyle(.grouped)
            .scrollContentBackground(.hidden)
            if let error {
                Text(error).foregroundStyle(.red).frame(maxWidth: .infinity, alignment: .leading)
            }
            HStack {
                Spacer()
                Button(labels.cancel) { NSApp.stopModal(withCode: .cancel) }
                    .keyboardShortcut(.cancelAction)
                Button(labels.create) {
                    error = submit(name, Int32(location), Int32(width) ?? 0, Int32(height) ?? 0, Int32(frameRate))
                }
                .keyboardShortcut(.defaultAction)
                .disabled(name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(20)
        .frame(minWidth: 400)
        .fixedSize(horizontal: false, vertical: true)
    }

    private func dimension(_ label: String, draft: Binding<String>) -> some View {
        let editable = Binding(get: { draft.wrappedValue }, set: {
            draft.wrappedValue = $0
            preset = options.presets.count
        })
        let step = Binding(get: { Int32(draft.wrappedValue) ?? options.minCanvasDimension }, set: {
            editable.wrappedValue = String($0)
        })
        return LabeledContent(label) {
            HStack(spacing: 4) {
                TextField(label, text: editable)
                    .labelsHidden()
                    .multilineTextAlignment(.trailing)
                    .frame(width: 70)
                Stepper(label, value: step, in: options.minCanvasDimension...options.maxCanvasDimension)
                    .labelsHidden()
            }
        }
    }

    private func selectPreset(_ index: Int) {
        preset = index
        guard options.presets.indices.contains(index) else { return }
        let settings = options.presets[index]
        width = String(settings.canvasWidth)
        height = String(settings.canvasHeight)
        frameRate = settings.frameRateIndex
    }
}
