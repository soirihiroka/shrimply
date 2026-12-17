# Workspace

Create a project, set its canvas dimensions and frame rate, and work across four
panes: the Inspector on the left, the Preview in the center, Scopes on the
right, and the Timeline along the bottom.

![Shrimply workspace with the Timeline menu to the left of the time ruler and the Audio Monitor on the right](../img/editor-workspace-scopes.svg)


## Header controls

- Toggle the left Inspector (<kbd>Ctrl+1</kbd> / <kbd>⌘1</kbd>), the bottom
  Timeline (<kbd>Ctrl+2</kbd> / <kbd>⌘2</kbd>), and the right Scopes pane from
  the three pane buttons in the header bar.
- Click the project name to rename it, the sliders icon for Project Settings
  (Settings, Info, and History), **Export** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>)
  to render, or the menu icon for application **Settings** (<kbd>Ctrl+,</kbd> /
  <kbd>⌘,</kbd>) and **Shortcuts** (<kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd>).

## Inspector, Media Bin, and Source

The left pane changes its tabs to match your current selection:

| Selection | Tabs shown | Purpose |
| --- | --- | --- |
| Nothing selected | Media Bin | Search project files, click **+** (Import File… or New Ebi File), drag assets onto tracks, and manage [Project Server](../servers/project-server.md) sync. |
| Video or audio clip | Effect, Source | Adjust playback, transforms, and [modifiers](effects.md) in Effect, or scrub the untrimmed source media on its own clock in Source without moving the timeline playhead. Click Info (ⓘ) for stream details. |
| [Ebi clip](media.md#ebi-clips) | Effect, Source (Source / Preview) | Effect shows [`reflect(...)`](../ebi/variables.md#reflected-inputs) inputs and Signals connections; Source toggles between the built-in Ebi code editor and an isolated scene preview. |
| [Caption clip](media.md#captions) | Text, Effect, Source | Edit text and writing direction in Text, or enable Layout and Appearance overrides in Effect. |
| [Transition](transitions.md) | Effect, Source | Pick the transition kind and curve in Effect, or play an A/B demonstration in Source. |
| Track or Comment | Track / Inspect, or Comment | Toggle tracks on or off, set caption track language, or edit timeline notes. |

## Preview tool rail

Along the left edge of the Preview canvas:

- Click the live FPS number to open the Performance inspector (frame timings,
  Clear, and Copy JSON).
- Toggle safe-area and alignment guides (scroll to zoom the canvas, middle-drag
  to pan, middle-click to fit).
- When an [Inference Server](../servers/compute-server.md) provides OCR, pause
  playback and click Text Selection to highlight and copy text directly from the
  rendered video frame.
- Selecting a [Paint clip](effects.md#paint-clips-and-tools) appends the vector
  drawing and onion-skin tools to the same rail.

## Scopes and Audio Monitor

Scopes is the right-hand analysis pane, separate from the Inspector. Focusing a
clip switches Scopes automatically to the default view for that clip type, and
the top menu lets you pick another mode at any time:

| Focused clip | Default mode | Modes available in dropdown |
| --- | --- | --- |
| Video clip or no selection | Waveform | Waveform and RGB Parade (live GPU color scopes of the composited frame). |
| Audio clip | Spectrogram | Spectrogram, Frequency Spectrum, Stereo Waveform (Left and Right), Waveform, and RGB Parade. |
| Ebi clip | Ebi Element Tree | Live element tree on top and computed style/layout properties below, with a canvas element picker button (plus Waveform and RGB Parade). |

### Live audio level meter

Right-click the header to the left of the time ruler to open the Timeline menu.
Turn on **Show audio monitor** to see stereo peak levels in dB on the right
edge of the timeline.
