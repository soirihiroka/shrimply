# Final Cut Pro

Open a Final Cut Pro XML export (`.fcpxml`) or an XML bundle (`.fcpxmld`)
to convert its first project timeline into a Shrimply project. If your file chooser
opens the bundle as a folder, select `Info.fcpxml` inside it.

## Export a timeline

1. In Final Cut Pro, activate the timeline you want to transfer.
2. Choose **File → Export XML**. Export one project at a time if you need separate
   Shrimply projects for several timelines.
3. Open the export in Shrimply, review the conversion warnings, and save the project.

Keep the referenced media available. Relative URLs resolve from the XML file's
folder, including the inside of an XML bundle. Clips with offline local files
retain their media references for relinking. Shrimply prefers original media
references and can read a proxy reference when there is no usable original path.
[Apple's XML export guide](https://support.apple.com/guide/final-cut-pro/verdbd66ae/mac)

## Transfer an edit for grading in DaVinci Resolve

Use **FCPXML** to hand off an edited Final Cut Pro timeline for conforming and
grading. In Resolve, choose **File → Import → Timeline** and select the export.
Keep the camera originals available so the colorist can relink the timeline. You
can open the same FCPXML export in Shrimply to inspect or continue editing the
timeline. [Blackmagic Design's Colorist Guide](https://documents.blackmagicdesign.com/UserManuals/DaVinci-Resolve-20-Colorist-Guide.pdf?_v=1757574010000#page=451)

## What transfers

- The project frame size and frame rate, when available.
- The primary storyline, connected clips, secondary storylines, and gaps between
  edit points. Timeline time starts at zero using the export's timecode origin.
- File-backed video, still images, and audio, including source trims, split
  audio edits, and basic clip volume.
- Compound and synchronized clips flattened to editable clips, and multicam
  edits flattened to explicitly selected angles.
- Basic fit, fill, scale, position, rotation, and opacity on media clips.
- Caption and title text with default styling, plus markers as comments.

Transitions become cuts. Retime curves, audio effects and channel routing, color
corrections, generator effects, and Motion template styling are omitted. Visual
adjustments on clip containers are omitted when their contents are flattened.
Check the converted edit against the original before continuing.
