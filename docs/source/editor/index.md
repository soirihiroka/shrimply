# Workspace

Create a project, set its canvas dimensions and frame rate, and work across four
panes: the Inspector on the left, the Preview in the center, Scopes on the
right, and the Timeline along the bottom.

![Shrimply workspace with the Timeline menu to the left of the time ruler and the Audio Monitor on the right](../img/editor-workspace-scopes.svg)


On desktop, choose a new `.shrimplydb` file for each project. This database
holds the timeline, project files, media references, edits, branches and checkpoints.
Keep the original media. Close all sessions before copying the database so
pending writes in its journal have reached the project file.

Open **Project Settings → History** to see the [branch graph](../servers/project-server.md#shared-projects-and-version-history).
**Check Out** starts at any revision. The first edit creates a branch.
**Make Default** changes which branch opens next time. Choose **Create Checkpoint…**
on any revision to group the edits since the previous checkpoint. Adding an
earlier checkpoint splits the group automatically. Project **Tags** organize
projects in the launcher.

Use **Save As…** to choose a format. A new `.shrimplydb` opens a copy
with all local branches, revisions and checkpoints. Choose a new filename and keep
the original media available. A `.shrimp` snapshot contains only the current
revision and leaves you on the open branch. Opening a snapshot imports a
fresh database and leaves the original file alone.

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
| [Ebi clip](media.md#ebi-clips) | Effect, Source (Code / Preview) | Effect shows [`reflect(...)`](../ebi/variables.md#reflected-inputs) inputs and Signals connections; Source toggles between the built-in Ebi code editor and an isolated scene preview. |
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

The **Scopes** pane sits to the right of the player. Choose a tab at the top
or open **…** to see tabs that don't fit. Drag the pane divider to make room
for more tabs. Selecting a clip opens its default view unless Console is active.

| Focused clip | Default tab | Other analysis tabs |
| --- | --- | --- |
| Video clip or no selection | Waveform | RGB Parade |
| Audio clip | Spectrogram | Frequency Spectrum, Stereo Waveform, Waveform, RGB Parade |
| Ebi clip | Elements | Waveform, RGB Parade |

For Ebi clips, select an element in the tree or use the pointer button to
pick it in the preview. The lower pane shows the selected element’s properties.

**Console** shows recent log messages from the running editor. Scroll up to
pause automatic scrolling and return to the bottom to follow new messages.
**Copy** copies the displayed history. **Clear** clears that history.

### Live audio level meter

Right-click the header to the left of the time ruler to open the Timeline menu.
Turn on **Show audio monitor** to see stereo peak levels in dB on the right
edge of the timeline.
