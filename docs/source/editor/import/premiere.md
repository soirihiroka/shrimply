# Adobe Premiere Pro

Open a Premiere Pro project (`.prproj`) or a legacy Final Cut Pro 7 XML export
(`.xml`, `xmeml` root). For XML, select a sequence in Premiere Pro and choose
**File → Export → Final Cut Pro XML** (see
[Adobe's XML export guide](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Legacy `xmeml` exports from other editors, including DaVinci Resolve, follow
the same conversion rules. See [Import](../import.md#media-handling-on-import) for MKV and
WebM handling.

Only the **Supported** and **Approximate** rows below are converted; everything
else is omitted.

| Premiere Pro feature | Status | What you get |
| --- | --- | --- |
| Sequence selection | Approximate | Only the first sequence in the file is imported. Export a single sequence to XML to choose another. |
| Project name, frame rate, and canvas size | Supported | Taken from the sequence. Uses Shrimply's default canvas size if dimensions are absent. |
| Video and audio tracks | Supported | Track order and enabled/muted state are preserved. |
| Exploded stereo tracks (`.xml`) | Supported | Paired stereo channel tracks exported by Premiere are reassembled into a single track. |
| Clips, cuts, gaps, trims, and clip enablement | Supported | File-backed video, image, and audio clips keep timeline range, source trims, duration, and enabled/muted state. |
| Overlapping clips | Approximate | Moved onto adjacent tracks. |
| Local media paths | Supported | Resolved from the project or XML. Native `.prproj` also falls back to stored relative paths when project and media move together. Offline files keep their paths for relinking. |
| Constant forward playback speed | Approximate | Preserved in native `.prproj`; omitted in `.xml`. |
| Transitions | Not imported | Become straight cuts. `.xml` recovers cut positions around transitions from transition alignment. |
| Reverse speed, freeze frames, and time remapping | Not imported | Omitted. |
| Data tracks and captions | Not imported | Omitted. |
| Nested sequences and multicam clips | Not imported | Omitted. |
| Generators, titles, and graphics | Not imported | Omitted. |
| Effects, keyframes, markers, and mixer routing | Not imported | Omitted. |
