# Getting Started

## Run Shrimply

Shrimply is currently pre-alpha software. See your platform's page for system
requirements and installation:

* [Linux](linux.md)
* [macOS](macos.md)
* [Windows](windows.md)
* [Android](android.md)
* Build from source: [Development](development.md)

## Create a project

Start Shrimply without a project path to open the launcher. Select
<span class="guilabel">Create Project</span>, then choose a name, canvas width, canvas height,
and frame rate. A new project is a `.shrimp` file and starts with a caption
track, a video track, and an audio track.

## Open a project

Select <span class="guilabel">Open Project</span> to open a `.shrimp`, `.sjson` (or legacy
`.json`), `.otio`, or `.kdenlive` project.

On Linux, double-click a `.shrimp` file to open it. If a file manager already
has a different default, use <span class="guilabel">Open With</span> and pick Shrimply or
Shrimply Qt.

## Build a timeline

Open the application menu and choose New Track to add a
caption, video, audio, or comment track. Drop or paste media onto a compatible
track, then select a clip to edit it in the inspector.

Essential shortcuts:

* <kbd>Space</kbd>: play or pause
* <kbd>S</kbd>: split every clip at the playhead
* <kbd>D</kbd>: delete the selection
* <kbd>Ctrl</kbd>+<kbd>Z</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>: undo / redo

In the GTK app, press <kbd>Ctrl</kbd>+<kbd>?</kbd> (or open **Keyboard Shortcuts** from the
application menu) to browse all shortcuts. See [Editor and Timeline](guides/editor.md) for
timeline editing tools, [Media](guides/media.md) for supported formats, and
[Modifiers, Keyframes, and Transitions](guides/modifiers.md) for keyframes, effects, and transitions.

## Save and export

Use Save or Save As to write the project.
Select <span class="guilabel">Export</span> to render a video or GIF, export captions, or write
project data. See [Export](guides/export.md) for formats, encoders, and command-line
rendering.
