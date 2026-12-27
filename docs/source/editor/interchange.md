# Timeline Interchange

Shrimply imports project and timeline files from other video editors and
exports editable timelines back out without decoding or re-encoding your media.

- **Import**: On desktop, choose **Open Project**, select a project or timeline
  file from another editor, and choose where to save the converted `.shrimplydb`
  project. Review any conversion warnings and check the timeline against the
  original edit before continuing.
- **Export**: Click **Export** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) and choose
  a timeline format under **Export → File type** to keep editing in another
  app. For rendered video, audio, or subtitle files, see [Export](export.md).

## Supported editors and formats

Open any editor or format page for detailed import and export tables, exact
conversion rules, and caveats.

| Editor or format | Import | Export |
| --- | --- | --- |
| [Adobe Premiere Pro](interchange/premiere.md) | `.prproj`, FCP7 XML (`.xml`) | FCP7 XML (`.xml`) |
| [Final Cut Pro](interchange/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), FCP7 XML (`.xml`) | `.fcpxml`, FCP7 XML (`.xml`) |
| [DaVinci Resolve](interchange/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` | `.otio`, `.fcpxml`, `.xml`, `.edl` |
| [Kdenlive](interchange/kdenlive.md) | `.kdenlive` | `.kdenlive`, `.otio` |
| [VEGAS Pro](interchange/vegas.md) | `.veg` | None |
| [OpenTimelineIO](interchange/otio.md) | `.otio` | `.otio` |
| [CMX 3600 EDL](interchange/edl.md) | None | `.edl` |

If your file picker opens a `.fcpxmld` bundle as a folder, select `Info.fcpxml`
inside it.

## Import feature matrix

| Feature | Premiere (`.prproj`) | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Resolve (`.drp` / `.drt`) | VEGAS (`.veg`) | Kdenlive (`.kdenlive`) | OTIO (`.otio`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Tracks, cuts, gaps, trims | Supported | Supported | Supported | Supported | Supported | Supported | Supported |
| Track / clip enablement | Supported | Supported | Supported | Approximate | Supported | Supported | Supported |
| Alternate media streams | Not imported | Supported | Supported | Supported | Approximate | Supported | Approximate |
| Speed, reverse, freeze | Approximate | Approximate | Approximate | Not imported | Approximate | Supported | Approximate |
| Cut transitions & fades | Approximate | Approximate | Approximate | Approximate | Approximate | Approximate | Approximate |
| Transform & crop (with keyframes) | Not imported | Approximate | Approximate | Not imported | Not imported | Approximate | Not imported |
| Opacity & blend modes | Not imported | Supported | Supported | Not imported | Approximate | Supported | Approximate |
| Visual effects & color | Not imported | Approximate | Approximate | Not imported | Not imported | Approximate | Not imported |
| Audio gain, pan & effects | Not imported | Approximate | Approximate | Not imported | Approximate | Approximate | Approximate |
| Titles & generators | Not imported | Approximate | Approximate | Not imported | Not imported | Approximate | Approximate |
| Captions / subtitles | Not imported | Not imported | Approximate | Approximate | Not imported | Approximate | Not imported |
| Nested / folded sequences | Not imported | Approximate | Approximate | Approximate | Not imported | Approximate | Approximate |
| Markers & comments | Not imported | Approximate | Approximate | Not imported | Approximate | Approximate | Approximate |

## Export feature matrix

| Feature | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Kdenlive (`.kdenlive`) | OpenTimelineIO (`.otio`) | CMX 3600 EDL (`.edl`) |
| --- | --- | --- | --- | --- | --- |
| Tracks, cuts, gaps, trims | Supported | Supported | Supported | Supported | One video track only |
| Track / clip enablement | Supported | Supported | Supported | Supported | Enabled clips only |
| Alternate media streams | Supported | Supported | Supported | Approximate | Not exported |
| Speed, reverse, freeze | Supported | Supported | Supported | Supported | Forward speed (`M2`) |
| Variable speed ramps | Not exported | Approximate | Not exported | Not exported | Not exported |
| Cut transitions & fades | Approximate | Approximate | Edge fades only | Approximate | Dissolves (`D`) |
| Transform & crop (with keyframes) | Approximate | Approximate | Approximate | Not exported | Not exported |
| Opacity & blend modes | Supported | Supported | Supported | Approximate | Not exported |
| Visual effects & color | Approximate | Approximate | Approximate | Not exported | Not exported |
| Audio gain, pan & effects | Approximate | Approximate | Approximate | Approximate | Not exported |
| Titles & generators | Approximate | Approximate | Approximate | Approximate | Not exported |
| Captions / subtitles | Not exported | Approximate | Not exported | Not exported | Not exported |
| Nested / folded sequences | Approximate | Approximate | Approximate | Approximate | Not exported |
| Markers & comments | Approximate | Approximate | Approximate | Approximate | Approximate (`* LOC:`) |
| Frame rate limits | Whole or NTSC | Any rational rate | Any rational rate | Any rational rate | 23.976, 24, 25, 29.97, 30 fps |

<span id="media-handling-on-import"></span>

## Media handling

- **On import**: Keep referenced media at the paths recorded in the source
  timeline (or in the same relative folders when moving a project between
  machines). Saving the converted project copies the streams from each
  referenced MKV or WebM file without re-encoding them. Shrimply uses MP4 when
  it can preserve all tracks and MKV for VP8 or other streams that need
  Matroska. Clips that share a source use one copy next to the new
  `.shrimplydb` file. You can relink missing media in Shrimply.
- **On export**: Exported timelines link directly to the original local media
  files, so send the source files alongside the exported timeline and relink
  them if you move them. Bound/embedded media must be relinked to local files
  before exporting a timeline.

To render an imported timeline from the terminal, open and save it as
`.shrimplydb` in the editor first; see [CLI](cli.md#render-a-project).
