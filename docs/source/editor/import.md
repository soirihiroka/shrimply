# Import

On desktop, choose **Open Project** and select the original project or timeline
file. For an imported format, choose where to save the converted `.shrimp`
project. Check the import warnings and compare the converted edit with the
original before continuing.

## Supported project formats

| Editor or format | Files |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` bundles, Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, Final Cut Pro XML exports |

If the file picker shows an FCPXML bundle as a folder, open its `Info.fcpxml`
file.

## Media handling on import

Keep referenced media available at the paths in the source timeline. Saving
the imported project writes remuxed MKV and WebM media as MP4 beside the new
`.shrimp` file. Clips that share a source share one MP4. Relink missing MKV or
WebM files before importing.

To render an imported timeline from the terminal, open and save it as `.shrimp`
in the editor first. See [CLI](cli.md#render-a-project).
