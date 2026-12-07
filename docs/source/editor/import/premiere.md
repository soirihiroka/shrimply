# Adobe Premiere Pro import

Open a Premiere Pro project (`.prproj`) or a Final Cut Pro XML export
(`.xml`) from Shrimply's project picker. Choose where to save the converted
`.shrimp` project.

For XML, select the sequence in Premiere Pro and choose **File → Export →
Final Cut Pro XML**. This export uses the legacy Final Cut Pro 7 interchange
format, whose XML root is `xmeml`. It also works for legacy XML exports from
other editors, including DaVinci Resolve.

- Both routes convert one sequence, including video and audio tracks, cuts,
  gaps, trims, track and clip enablement, and local file references. The
  importer uses the first sequence if the file contains several. To choose a
  specific sequence, export just that sequence from Premiere.
- Native Premiere projects also carry supported constant forward playback
  speed. XML imports recover edit points around transitions and reassemble
  stereo tracks that Premiere exports as paired channel tracks. Overlapping
  clips move to adjacent tracks.
- The import summary reports offline media and skipped content. Transitions
  become cuts. Nested and multicam sequences, graphics, effects, captions,
  markers, mixer routing, and animation may need to be rebuilt in Shrimply.

Keep the source media available at the paths in the project. For a native
Premiere project, Shrimply can also use its stored relative media paths when
you move the project and its media together.

See Adobe's instructions for [exporting Final Cut Pro XML from Premiere](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html).
