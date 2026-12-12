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

void split_close(Split *s);

EMSCRIPTEN_KEEPALIVE Split *split_open(int w, int h, unsigned count)
{
    if (w <= 0 || h <= 0 || w > 3840 || h > 2160 || w % 8 || h % 2) return NULL;
    if (count > (SIZE_MAX - sizeof(Split)) / sizeof(AV1RawFilmGrainParams)) return NULL;
    Split *s = av_mallocz(sizeof(*s) + (size_t)count * sizeof(*s->params));
    if (!s) return NULL;
    if (ff_cbs_init(&s->decoder.cbc, AV_CODEC_ID_AV1, NULL) < 0) goto fail;
    if (ff_cbs_init(&s->writer, AV_CODEC_ID_AV1, NULL) < 0) goto fail;
    s->context.priv_data = &s->decoder;
    s->frame = av_frame_alloc();
    if (!s->frame) goto fail;
    s->frame->width = w;
    s->frame->height = h;
    s->frame->format = AV_PIX_FMT_YUV420P;
    s->table = av_malloc_array(grain_words(w,h), sizeof(uint32_t));
    if (!s->table) goto fail;
    s->count = count;
    return s;
fail:
    split_close(s);
    return NULL;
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

EMSCRIPTEN_KEEPALIVE int split_packet(Split *s, unsigned i, const uint8_t *data, unsigned len)
{
    CodedBitstreamFragment *frag = &s->fragment;
    AV1DecContext *d = &s->decoder;
    ff_cbs_fragment_reset(frag);
    if (i >= s->count || ff_cbs_read(d->cbc, frag, NULL, data, len) < 0) return -1;
    AV1RawFrameHeader *hdr = NULL;
    for (int u = 0; u < frag->nb_units; u++) {
        AV1RawOBU *obu = frag->units[u].content;
        if (!obu) continue;
        int type = obu->header.obu_type;
        if (type != AV1_OBU_FRAME && type != AV1_OBU_FRAME_HEADER) continue;
        if (hdr) return -1;
        hdr = type == AV1_OBU_FRAME ? &obu->obu.frame.header : &obu->obu.frame_header;
    }
    const CodedBitstreamAV1Context *av1 = d->cbc->priv_data;
    const AV1RawSequenceHeader *seq = av1->sequence_header;
    if (!hdr || !seq || !hdr->show_frame || hdr->show_existing_frame ||
        seq->seq_profile || seq->color_config.mono_chrome || av1->bit_depth != 8 ||
        av1->upscaled_width != s->frame->width || av1->frame_height != s->frame->height)
        return -1;
    if (!seq->film_grain_params_present) return 0;
    d->raw_frame_header = hdr;
    memset(&d->cur_frame.film_grain, 0, sizeof(d->cur_frame.film_grain));
    load_grain_params(d);
    s->params[i] = d->cur_frame.film_grain;
    for (int r = 0; r < 8; r++)
        if (hdr->refresh_frame_flags & (1 << r))
            d->ref[r].film_grain = s->params[i];
    int active = hdr->film_grain.apply_grain;
    if (active && !s->params[i].apply_grain) return -1;
    hdr->film_grain.apply_grain = 0;
    if (ff_cbs_write_fragment_data(s->writer, frag) < 0) return -1;
    return active ? frag->data_size : 0;
}

EMSCRIPTEN_KEEPALIVE uint8_t *split_data(Split *s) { return s->fragment.data; }

// Synthesize the seed-dependent tables only when an output is requested.
EMSCRIPTEN_KEEPALIVE uint32_t *split_grain(Split *s, unsigned i)
{
    if (i >= s->count) return NULL;
    s->decoder.cur_frame.film_grain = s->params[i];
    av_frame_remove_side_data(s->frame, AV_FRAME_DATA_FILM_GRAIN_PARAMS);
    if (export_film_grain(&s->context, s->frame) < 0) return NULL;
    memset(s->table, 0, grain_words(s->frame->width, s->frame->height)*4);
    grain_prepare(s->frame, s->table);
    return s->table;
}

EMSCRIPTEN_KEEPALIVE int split_grain_bytes(const Split *s)
{
    return 4 * grain_words(s->frame->width, s->frame->height);
}
