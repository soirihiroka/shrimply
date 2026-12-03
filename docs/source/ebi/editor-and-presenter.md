# Shrimply and Presenter

## Using Ebi in Shrimply

Drag a `.ebi` file onto a video track, or import it with
Add → Import Media….

Saving the source, an imported module, or a data file updates the clip. Extend the clip on the timeline if you add more time to the source. Values exposed with `reflect(...)` appear as editable controls in the inspector.

### Inspecting elements in GTK

In the GTK editor, pause playback, select a Ebi clip, then click a rendered
shape in the preview (or right-click it and choose **Inspect Ebi Element**).
The popover shows the element's name, kind, containing groups, constructor
line, and helper call sites, with copy buttons for `file:line:column` or the
source line. Inspection respects clip transforms and preview zoom; disable
external warp/distortion modifiers when inspecting source geometry.

### Editing Ebi parameters from the CLI

Use the project CLI ([Agent Editing CLI](../integrations/cli.md)) to inspect or update a clip's
reflected overrides inside a `.shrimp` project:

* `shrimply ebi get` reports canonical keys, labels, defaults, current
  values, and types.
* `shrimply ebi set` applies typed JSON `parameters` and separate
  `reset_keys` (JSON `null` is a value, not a reset).

## Ebi Presenter

Open a finite 2D slide deck directly with `ebi-presenter deck.ebi`.

* Playback starts on open and pauses at the first `page()` stop.
* <kbd>Right</kbd>, <kbd>Page Down</kbd>, or <kbd>Space</kbd> advances to the next stop.
* <kbd>Left</kbd> or <kbd>Page Up</kbd> jumps back to the previous stop (or returns to
  the last reached stop during a transition).
* <kbd>F11</kbd> toggles fullscreen; <kbd>Escape</kbd> exits fullscreen.

Place `page()` in the outer animation sequence wherever playback should
pause. Ordinary Ebi rendering treats `page()` as zero duration; use
`wait(duration)` for timed holds. Layers persist across pages, so hide or
animate out earlier elements when advancing:

```ebi
bg(Color("#121826"))
let first = <Label font_size={64pt}>First page</Label>
<Animation>{first}</Animation>
page()
first.shift([-120%, 0%], duration=0s)
let second = <Label font_size={64pt}>Second page</Label>
<Animation>{second}</Animation>
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Label font_size={64pt}>Third page</Label>
<Animation>{third}</Animation>
page()
```

### Release archives

Tags beginning with `ebi-presenter-v` publish release archives to GitHub
Releases:

* **Linux (x86_64)**: targets Ubuntu 26.04 with GTK 4 and Pango 1.57
  (`libgtk-4-1`, `libpango-1.0-0`, `libpangocairo-1.0-0`).
* **macOS (Apple Silicon)**: includes native libraries in `lib/`; keep that
  directory beside the executable.
