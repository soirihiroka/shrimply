# Timeline

## Tracks

| Track | Holds |
| --- | --- |
| Video | Footage, images, text, shapes, Paint drawings, 3D scenes, and procedural clips. Upper tracks draw over lower ones. |
| Audio | Music, dialogue, recordings, and generated speech. |
| Captions | Timed subtitles you can render in video or [export separately](export.md#captions-and-plain-text). |
| Comments | Color-coded timeline notes excluded from preview and export. |

Click <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Add"> **Add**
in a track header (or drag files from your file manager or Media Bin) to place
media at the playhead. When multiple tracks of the same type are selected, the
file is added to each of them. Newly created items stop before the next clip on
that track.

To turn subtitles into editable text, select one or more captions, right-click
one of them, and choose **Convert to Text Clips**. Each selected caption moves
to a new video track for its source track and keeps its start and end times.
Unselected captions stay in place.

To replace a whole caption track, right-click its header and choose
**Convert to Video Track**. Converted text appears in the video and is no
longer included in subtitle exports. Undo restores the original captions.

## Tool rail and drag collision modes

The vertical rail on the far-left edge of the timeline controls snapping,
pointer tools, and what happens when a dragged clip overlaps existing clips:

| Group | Tool | Shortcut | Behavior |
| --- | --- | --- | --- |
| Snapping | Magnet | <kbd>N</kbd> | Snaps moves, trims, and cuts to the playhead, clip edges, repeat cycles, and [detected beats](#beat-detection). |
| Cursor | Pointer | <kbd>V</kbd> | Select, drag, and trim clips (<kbd>Alt+X</kbd> switches between Pointer and Cut). |
| Cursor | Cut | <kbd>C</kbd> | Click a clip to split it at that frame. |
| Drag mode | Overwrite / Insert | <kbd>Alt+O</kbd> | Trims or splits underlying clips where you drop a clip. |
| Drag mode | Block | <kbd>Alt+B</kbd> | Stops dragged clips against neighboring clips on the same track. |
| Drag mode | New Track | <kbd>Alt+N</kbd> | Places colliding drops onto a new track instead of overwriting. |

## Editing, groups, and folded sequences

- Drag a clip's left or right edge to trim, press <kbd>S</kbd> to split all
  tracks at the playhead (<kbd>Ctrl+K</kbd> / <kbd>⌘K</kbd> splits selected
  clips only), or press <kbd>Q</kbd> and <kbd>W</kbd> to ripple-trim the clip
  start or end to the playhead.
- Select clips (or click an empty gap on a track) and press <kbd>D</kbd> or
  <kbd>Delete</kbd> to delete; use <kbd>Shift+D</kbd> or <kbd>Shift+Delete</kbd>
  to ripple-delete and close the gap. On desktop, right-click an audio clip and
  choose **Remove Silences** to cut silent intervals automatically.
- Press <kbd>Ctrl+G</kbd> / <kbd>⌘G</kbd> to group clips so they move together
  (<kbd>Ctrl+Shift+G</kbd> / <kbd>⌘⇧G</kbd> ungroups).
- Right-click selected clips and choose **Fold Sequence** to nest them inline on
  the timeline. Inside an expanded folded sequence, right-click to add tracks at
  the top or bottom, move clips back out, or choose **Unlink Folder** to detach
  an independent copy.

## Beat detection

Shrimply can analyze rhythm and music clips to draw bar and beat lines across
the timeline for beat-aligned editing.

![Beat detection grid showing solid green bar lines with dots every fourth beat and dashed green beat lines](../img/editor-beat-grid.svg)


### Enabling beat snapping

Beat snapping uses per-clip analysis together with timeline snapping:

1. Select a file-backed audio clip and enable **Beat Detection** in the
   Inspector's Effect tab (or right-click the audio clip on the timeline and
   choose **Enable Beat Detection**).
2. Turn on Magnet (<kbd>N</kbd>) on the tool rail.
3. Right-click the header to the left of the time ruler to open the Timeline
   menu. Check that **Show beats** is on (the default).

### Reading and clearing beat markers

- Every 4th beat (a bar) draws a solid green line across the tracks with a green
  dot on the audio clip; intermediate beats draw dashed green lines. Zooming out
  hides beat lines first and bar lines at wide zoom levels.
- Markers automatically follow the clip's [playback speed](effects.md#built-in-clip-cards)
  (including reverse playback) and repeat mode, snapping to the project frame
  grid.
- Clips without a steady pulse report *No reliable beat detected*. Beat markers
  are automatic and cannot be dragged manually; disable **Beat Detection** on
  the clip to clear them.

## Recording and live capture

- Move the playhead to the start time and click the Record icon in a video or
  audio track header. Playback runs during capture and stops automatically
  before the next clip on that track.
- Right-click a track's Record icon to choose between microphone inputs,
  **Screen Recording** (desktop), or camera inputs (web).
- Choose **Add → Add clip… → Live Video** or **Live Microphone** to place a
  reusable capture slot on the timeline and control recording from the
  Inspector.
- On Android, select a **Live Video** clip and choose a camera in **Live Input**.
  Tap **Enable Camera** for a local project or **Share Camera with Project**
  for a shared project. Allow camera access and tap **Record Clip**. Capture
  is video-only. Leaving the editor stops the camera.

## Keyboard shortcuts and presets

Press <kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd> (or choose **Shortcuts** from the
project menu) to search and customize bindings across all nine scopes, or
import and export `shrimply-shortcuts.toml` files. The preset selector includes
Shrimply (default), Premiere Pro, DaVinci Resolve, Final Cut Pro, Kdenlive,
VEGAS Pro, CapCut, Windows, and Bog.

| Default shortcut | Action |
| --- | --- |
| <kbd>Space</kbd>, <kbd>K</kbd>, <kbd>L</kbd> | Play/Pause, Pause, and Play forward (press <kbd>L</kbd> again to increase speed) |
| <kbd>Left</kbd> / <kbd>Right</kbd> (<kbd>Shift</kbd> for ±5) | Step 1 frame (or 5 frames) |
| <kbd>Up</kbd> / <kbd>Down</kbd> | Jump to previous or next edit point |
| <kbd>S</kbd> / <kbd>Ctrl+K</kbd> (<kbd>⌘K</kbd>) | Split all tracks / split selected clips at playhead |
| <kbd>Q</kbd> / <kbd>W</kbd> | Ripple-trim clip start or end to playhead |
| <kbd>D</kbd> / <kbd>Shift+D</kbd> | Delete selection or gap / ripple-delete selection |
| <kbd>Ctrl+D</kbd> (<kbd>⌘D</kbd>) / <kbd>Ctrl+R</kbd> (<kbd>⌘R</kbd>) | Duplicate selection / change clip speed |
| <kbd>Ctrl+Shift+V</kbd> (<kbd>⌘⇧V</kbd>) | Replace Properties on selected clips |
| <kbd>Z</kbd> / <kbd>F11</kbd> (<kbd>⌘⌃F</kbd>) | Toggle timeline zoom / fullscreen preview |
