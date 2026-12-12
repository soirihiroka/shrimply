// Keep AV1 entropy and reference decoding in Chromium. During indexing,
// split out only the display grain, leaving compressed tile data intact.
// Use the same grain inheritance and conversion code as FFmpeg.
#include <emscripten/emscripten.h>
#include "libavcodec/av1dec.c"

int grain_words(int w, int h);
void grain_prepare(const AVFrame *frame, uint32_t *dst);

typedef struct {
    AV1DecContext decoder;
    AVCodecContext context;
    CodedBitstreamContext *writer;
    CodedBitstreamFragment fragment;
    AVFrame *frame;
    uint32_t *table;
    unsigned count;
    AV1RawFilmGrainParams params[];
} Split;

EMSCRIPTEN_KEEPALIVE Split *split_open(int w, int h, unsigned count)
{
    if (count > (SIZE_MAX - sizeof(Split)) / sizeof(AV1RawFilmGrainParams)) abort();
    Split *s = av_mallocz(sizeof(*s) + (size_t)count * sizeof(*s->params));
    if (!s || ff_cbs_init(&s->decoder.cbc, AV_CODEC_ID_AV1, NULL) < 0) abort();
    if (ff_cbs_init(&s->writer, AV_CODEC_ID_AV1, NULL) < 0) abort();
    s->context.priv_data = &s->decoder;
    s->frame = av_frame_alloc();
    if (!s->frame) abort();
    s->frame->width = w;
    s->frame->height = h;
    s->frame->format = AV_PIX_FMT_YUV420P;
    s->table = av_malloc_array(grain_words(w,h), sizeof(uint32_t));
    if (!s->table) abort();
    s->count = count;
    return s;
}

EMSCRIPTEN_KEEPALIVE void split_close(Split *s)
{
    ff_cbs_fragment_free(&s->fragment);
    ff_cbs_close(&s->decoder.cbc);
    ff_cbs_close(&s->writer);
    av_frame_free(&s->frame);
    av_free(s->table);
    av_free(s);
}

EMSCRIPTEN_KEEPALIVE unsigned split_packet(Split *s, unsigned i, const uint8_t *data, unsigned len)
{
    CodedBitstreamFragment *frag = &s->fragment;
    AV1DecContext *d = &s->decoder;
    ff_cbs_fragment_reset(frag);
    if (i >= s->count || ff_cbs_read(d->cbc, frag, NULL, data, len) < 0) abort();
    AV1RawFrameHeader *hdr = NULL;
    for (int u = 0; u < frag->nb_units; u++) {
        AV1RawOBU *obu = frag->units[u].content;
        if (!obu) continue;
        int type = obu->header.obu_type;
        if (type != AV1_OBU_FRAME && type != AV1_OBU_FRAME_HEADER) continue;
        if (hdr) abort();
        hdr = type == AV1_OBU_FRAME ? &obu->obu.frame.header : &obu->obu.frame_header;
    }
    if (!hdr) abort();
    d->raw_frame_header = hdr;
    memset(&d->cur_frame.film_grain, 0, sizeof(d->cur_frame.film_grain));
    load_grain_params(d);
    s->params[i] = d->cur_frame.film_grain;
    for (int r = 0; r < 8; r++)
        if (hdr->refresh_frame_flags & (1 << r))
            d->ref[r].film_grain = s->params[i];
    int active = hdr->film_grain.apply_grain;
    if (active && !s->params[i].apply_grain) abort();
    hdr->film_grain.apply_grain = 0;
    if (ff_cbs_write_fragment_data(s->writer, frag) < 0) abort();
    return active ? frag->data_size : 0;
}

EMSCRIPTEN_KEEPALIVE uint8_t *split_data(Split *s) { return s->fragment.data; }

// Synthesize the seed-dependent tables only when an output is requested.
EMSCRIPTEN_KEEPALIVE uint32_t *split_grain(Split *s, unsigned i)
{
    if (i >= s->count) abort();
    s->decoder.cur_frame.film_grain = s->params[i];
    av_frame_remove_side_data(s->frame, AV_FRAME_DATA_FILM_GRAIN_PARAMS);
    if (export_film_grain(&s->context, s->frame) < 0) abort();
    memset(s->table, 0, grain_words(s->frame->width, s->frame->height)*4);
    grain_prepare(s->frame, s->table);
    return s->table;
}
