"""Insert local loop-filter hooks into build-only copies of FFmpeg translation units."""

from pathlib import Path
import sys

root = Path(sys.argv[1]) / "libavcodec"
out = Path(sys.argv[2])
for unit, fragment, marker in [
    ("hevc/filter.c", "hevc/sao.inc", "    // flags indicating unfilterable edges"),
    (
        "vp8.c",
        "vpx/vp8.inc",
        "        if (s->deblock_filter)\n            filter_level_for_mb(",
    ),
    ("vp9lpf.c", "vpx/vp9.inc", "    /* FIXME: In how far can we interleave"),
]:
    source = (root / unit).read_text()
    if unit == "vp8.c":
        # The first worker exchanges pixels with the previous group's
        # bottom border. Drain its last filters before reading the next group.
        handoff = "mb_x + (is_vp7 ? 2 : 1) + s->mb_width + 3,"
        if source.count(handoff) != 1:
            raise RuntimeError("Review the VP8 row handoff after FFmpeg changes")
        source = source.replace(handoff, "0xFFFF,")
    if source.count(marker) != 1:
        raise RuntimeError(f"Review the hook for {unit} after FFmpeg changes")
    body = (
        "    extern uint32_t *filter_records(AVCodecContext *, int, int);\n"
        + Path(fragment).read_text()
    )
    (out / Path(unit).name).write_text(source.replace(marker, body + marker))
