import AppKit

let application = NSApplication.shared
application.setActivationPolicy(.regular)
application.appearance = NSAppearance(named: .aqua)
let frame = NSRect(x: 80, y: 80, width: 112, height: 64)
let window = NSWindow(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
let plate = NSView(frame: NSRect(origin: .zero, size: frame.size))
plate.wantsLayer = true
plate.layer!.backgroundColor = NSColor(srgbRed: 0.04, green: 0.32, blue: 0.72, alpha: 1.0).cgColor
window.contentView = plate

func makeSpinner(x: CGFloat) -> NSProgressIndicator {
    let spinner = NSProgressIndicator(frame: NSRect(x: x, y: 24, width: 16, height: 16))
    spinner.style = .spinning
    spinner.controlSize = .small
    spinner.isIndeterminate = true
    spinner.isDisplayedWhenStopped = false
    plate.addSubview(spinner)
    return spinner
}
let inherited = makeSpinner(x: 20)
let selected = makeSpinner(x: 76)
func setSelected(_ onAccent: Bool) {
    if (selected.appearance != nil) == onAccent { return }
    selected.appearance = onAccent ? NSAppearance(named: .darkAqua)! : nil
}

setSelected(true)
window.makeKeyAndOrderFront(nil)
application.activate()
inherited.startAnimation(nil)
selected.startAnimation(nil)

func luminance(_ color: NSColor) -> Double {
    let rgb = color.usingColorSpace(.sRGB)!
    return 0.2126 * rgb.redComponent + 0.7152 * rgb.greenComponent + 0.0722 * rgb.blueComponent
}
func sample(_ name: String) -> (Double, Double, Double) {
    window.displayIfNeeded()
    let bitmap = plate.bitmapImageRepForCachingDisplay(in: plate.bounds)!
    plate.cacheDisplay(in: plate.bounds, to: bitmap)
    try! bitmap.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: name + ".png"))
    let scale = bitmap.pixelsWide / Int(frame.width)
    func brightest(from start: Int) -> Double {
        (start * scale..<(start + 16) * scale).flatMap { x in
            (24 * scale..<40 * scale).map { y in luminance(bitmap.colorAt(x: x, y: y)!) }
        }.max()!
    }
    return (brightest(from: 20), brightest(from: 76), luminance(bitmap.colorAt(x: 4, y: 4)!))
}

RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.5))
precondition(inherited.effectiveAppearance.name == .aqua)
precondition(selected.effectiveAppearance.name == .darkAqua)
let active = sample("selected")
print("Brightest inherited \(active.0), selected \(active.1), accent fill \(active.2)")
precondition(active.1 > active.2 + 0.17 && active.1 > active.0 + 0.17, "Selected spinner should render a light foreground on blue")
setSelected(false)
RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.25))
precondition(selected.appearance == nil && selected.effectiveAppearance.name == .aqua)
let reset = sample("unselected")
print("Brightest inherited \(reset.0), restored \(reset.1), accent fill \(reset.2)")
precondition(abs(reset.0 - reset.1) < 0.08, "Spinner should return to standard light-mode foreground")
