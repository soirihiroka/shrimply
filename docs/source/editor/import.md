# Import

On desktop, choose **Open Project**, select a project or timeline file from
another video editor, and choose where to save the converted `.shrimplydb` project.
Review any conversion warnings and check the timeline against the original edit
before continuing.

## Supported project and timeline formats

| Editor or format | Accepted files |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

If your file picker opens a `.fcpxmld` bundle as a folder, select `Info.fcpxml`
inside it.

## Media handling on import

Keep referenced media at the paths recorded in the source timeline (or in the
same relative folders when moving a project between machines). Saving the
converted project losslessly remuxes referenced MKV and WebM sources to MP4 next
to the new `.shrimplydb` file, sharing one MP4 across clips that reference the same
source. Relink missing MKV or WebM files in the original editor before
converting; other offline files keep their saved paths so you can relink them in
Shrimply.

To render an imported timeline from the terminal, open and save it as `.shrimplydb`
in the editor first; see [CLI](cli.md#render-a-project).
