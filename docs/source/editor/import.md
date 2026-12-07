# Import

Shrimply opens `.shrimp` projects directly and performs one-way conversions for
external timeline formats.

## Supported project formats

- **[Kdenlive](import/kdenlive.md)** (`.kdenlive`) — converts the active
  timeline, supported media, generators, effects, masks, audio gain/fades, and
  subtitles into a new Shrimply project.
- **OpenTimelineIO** (`.otio`) — imports tracks, clips, trims, and gaps into a
  new Shrimply project.

## Media handling on import

Saving an imported OpenTimelineIO or Kdenlive project writes any remuxed MKV
and WebM MP4 derivatives beside the new `.shrimp` file. Clips that share a
source share one MP4. Relink missing MKV or WebM files before importing.

To render an imported timeline from the terminal, open and save it as `.shrimp`
in the editor first. See [CLI](cli.md#render-a-project).
