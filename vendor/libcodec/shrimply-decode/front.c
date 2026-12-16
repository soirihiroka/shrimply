// LGPL-3.0-or-later. Link this translation unit ahead of libavcodec.a to
// intercept reconstruction after FFmpeg has parsed each macroblock.
#define ff_h264_hl_decode_mb cpu_mb
#include "libavcodec/h264_mb.c"
#undef ff_h264_hl_decode_mb

#include "libavutil/mem.h"
#include "libavutil/opt.h"
#include "libavcodec/codec_internal.h"
#include <pthread.h>
#if defined(__wasm_simd128__)
#include <wasm_simd128.h>
#elif defined(__SSE2__)
#include <emmintrin.h>
#endif

#ifdef __EMSCRIPTEN__
#include <emscripten/emscripten.h>
#define API EMSCRIPTEN_KEEPALIVE
#else
#define API
#endif

enum { H264, HEVC, VP8, VP9, AV1 };

// Each slice owns disjoint ranges of the record table and coefficient arena.
// FFmpeg joins its slice workers before the ranges are packed.
enum { MAX_PARTS = 64, RECORD = 7, PAYLOAD = 24*8 + 2*3, HEADER = 4, SPANS = MAX_PARTS*2 };
typedef struct {
    pthread_t worker;
    int first, seen, active, end;
    uint8_t pad[64 - sizeof(pthread_t) - 4*sizeof(int)]; // Keep hot counters on separate cache lines.
} Part;

// Benchmark only. Each instance owns one padded, immutable compressed stream.
typedef struct {
    AVCodecContext *codec;
    AVFrame *frame;
    AVPacket *packet;
    uint8_t *stream;
    int kind, visible, records, draining, simd;
    int width, height, mode, workers, total, kernel;
    Part parts[MAX_PARTS];
    uint32_t *words;
} Front;

static int payload_start(int total, int first)
{
    return HEADER + RECORD*total + SPANS + PAYLOAD*first;
}

API int front_capacity(const Front *f)
{
    if ((f->mode && f->kind) || f->kind == AV1)
        return 16 + f->width*f->height*3/2 + f->records*4;
    return f->mode ? payload_start(f->total, f->total)*4 : f->width*f->height*3/2;
}

static void transfer(Front *f, const AVFrame *frame, int start, int rows, uint8_t *dst, int feedback)
{
    for (int c = 0; c < 3; ++c) {
        int w = f->width >> !!c;
        int y = start >> !!c;
        int end = (start + rows) >> !!c;
        if (f->kind == AV1) {
            int visible = f->visible >> !!c;
            memset(dst + visible*w,0,(end-visible)*w);
            if (frame->linesize[c] == w) {
                memcpy(dst, frame->data[c], visible*w);
                dst += w * end;
                continue;
            }
            end = visible;
        }
        for (; y < end; ++y)
            if (feedback)
                memcpy(frame->data[c] + y*frame->linesize[c], dst + y*w, w);
            else
                memcpy(dst + y*w, frame->data[c] + y*frame->linesize[c], w);
        dst += w * (f->height >> !!c);
    }
}

extern const FFCodec ff_libdav1d_decoder;
int grain_words(int w, int h);
void grain_prepare(const AVFrame *frame, uint32_t *dst);
static uint32_t *metadata(Front *f) {
    return f->words + 4 + f->width*f->height*3/8;
}

// Called on disjoint CTBs, macroblocks or superblocks by slice workers.
uint32_t *filter_records(AVCodecContext *ctx, int index, int size) {
    Front *f = ctx->opaque;
    if (index < 0 || index >= f->records/size || ctx->width != f->width ||
        ctx->height > f->height || ctx->pix_fmt != AV_PIX_FMT_YUV420P) abort();
    return metadata(f) + index*size;
}

// The caller supplies access unit boundaries and owns the input bytes.
API Front *front_open(uint8_t *stream, int w, int h, int mode, int threads, int kind, int delay, int stock)
{
    const enum AVCodecID ids[] = {AV_CODEC_ID_H264, AV_CODEC_ID_HEVC, AV_CODEC_ID_VP8, AV_CODEC_ID_VP9};
    const AVCodec *decoder = kind == AV1 ? &ff_libdav1d_decoder.p : avcodec_find_decoder(ids[kind]);
    Front *f = av_mallocz(sizeof(*f));
    f->codec = avcodec_alloc_context3(decoder);
    f->codec->thread_count = threads;
    // Real H.264 commonly has just one slice and delayed B pictures. Only
    // the constrained reconstruction kernels require slice-local hooks.
    f->codec->thread_type = kind == H264 && !mode ? FF_THREAD_FRAME : FF_THREAD_SLICE;
    f->codec->err_recognition = AV_EF_EXPLODE;
    f->codec->apply_cropping = 0;
    f->kind = kind;
    f->visible = h;
    h = FFALIGN(h, 16);
    if (kind == AV1) {
        f->records = grain_words(w,h);
        f->simd = mode && !stock;
        if (av_opt_set_int(f->codec->priv_data, "max_frame_delay", delay, 0) < 0) abort();
        if (mode) f->codec->export_side_data |= AV_CODEC_EXPORT_DATA_FILM_GRAIN;
    }
    if (kind == HEVC) f->records = ((w+31)/32)*((h+31)/32)*6;
    if (kind == VP8) f->records = w*h/256;
    if (kind == VP9) f->records = ((w+63)/64)*((h+63)/64)*160;
    f->codec->opaque = mode ? f : NULL;
    if (avcodec_open2(f->codec, decoder, NULL) < 0) abort();
    if (kind != AV1 && threads > 1 && !(f->codec->active_thread_type & f->codec->thread_type)) abort();
    f->frame = av_frame_alloc();
    f->packet = av_packet_alloc();
    f->stream = stream;
    f->width = w;
    f->height = h;
    f->total = w*h/256;
    f->mode = mode;
    f->words = av_mallocz(front_capacity(f));
    if (!f->words) abort();
    return f;
}

API void front_close(Front *f)
{
    avcodec_free_context(&f->codec);
    av_frame_free(&f->frame);
    av_packet_free(&f->packet);
    av_free(f->words);
    av_free(f);
}

API uint32_t *front_data(Front *f) { return f->words; }

// Only instrument the software baseline during validation.
API int front_configure(Front *f, int software, int kernel) {
    f->kernel = kernel;
    f->codec->opaque = software || !f->mode ? NULL : f;
    if (f->kind == VP8)
        f->codec->skip_loop_filter = f->codec->opaque ? AVDISCARD_ALL : AVDISCARD_DEFAULT;
    if (f->kind || !f->mode) return f->codec->thread_count;
    int peak = f->workers;
    f->workers = 0;
    return peak;
}

API void front_pixels(Front *f)
{
    transfer(f, f->frame, 0, f->height, (uint8_t *)f->words, 0);
}

#ifndef __EMSCRIPTEN__
// Write the AV1 surface straight into the write-only Vulkan staging view.
// No CPU reference depends on this upload.
API void front_stage_av1(Front *f, uint8_t *dst, size_t len)
{
    if (f->kind != AV1 || !f->mode || !f->codec->opaque) abort();
    int pixels = f->width*f->height*3/2;
    int grain = metadata(f)[0] & 7;
    if (len != (grain ? front_capacity(f) : pixels)) abort();
    if (grain) {
        memcpy(dst, f->words, 16);
        dst += 16;
        memcpy(dst + pixels, metadata(f), f->records*4);
    }
    transfer(f, f->frame, 0, f->height, dst, 0);
}
#endif

API void front_feedback(Front *f, const uint8_t *pixels)
{
    if (!f->kind || f->kind == AV1 || !f->codec->opaque) abort();
    transfer(f, f->frame, 0, f->height, (uint8_t *)pixels, 1);
}

static int decode(Front *, uint32_t, int, int);
#include "h264/reconstruction.inc"

// INT32_MIN requests more input, 0 is software output, a negative length is raw YUV.
// Positive values describe compute inputs (H.264 packs them after decode).
static int decode(Front *f, uint32_t offset, int length, int reset)
{
    if (reset) {
        avcodec_flush_buffers(f->codec);
        f->draining = 0;
    }
    if (f->codec->opaque && f->kind != AV1) {
        if (f->kind) memset(metadata(f), 0, f->records*4);
        else memset(f->parts, 0, sizeof(f->parts));
    }
    int total = f->total;

#ifdef __wasm_simd128__
    extern _Thread_local int av1_simd;
    if (f->kind == AV1) av1_simd = f->simd;
#endif
    if (length) {
        f->packet->data = f->stream + offset;
        f->packet->size = length;
        if (avcodec_send_packet(f->codec, f->packet) < 0) abort();
    } else if (!f->draining) {
        if (avcodec_send_packet(f->codec, NULL) < 0) abort();
        f->draining = 1;
    }
    int status = avcodec_receive_frame(f->codec, f->frame);
    if (length && status == AVERROR(EAGAIN)) return INT32_MIN;
    if (status < 0 ||
        f->frame->format != AV_PIX_FMT_YUV420P || f->frame->width != f->width ||
        f->frame->height != (f->kind >= VP8 ? f->visible : f->height) || f->frame->decode_error_flags) abort();

    if (!f->codec->opaque) return 0;
    if (!f->kind) return collect(f, total);
    if (f->kind == AV1) {
        memset(metadata(f), 0, f->records*4);
        grain_prepare(f->frame,metadata(f));
        if (!(metadata(f)[0] & 7)) {
            // Reuse the raw-picture upload. No lookup tables or kernel.
#ifdef __EMSCRIPTEN__
            front_pixels(f);
#endif
            return -f->width*f->height*3/2;
        }
    }
#ifndef __EMSCRIPTEN__
    if (f->kind != AV1)
#endif
        transfer(f, f->frame, 0, f->height, (uint8_t *)(f->words + 4), 0);
    f->words[0] = f->width;
    f->words[1] = f->height;
    f->words[2] = f->kind == AV1 ? f->visible : f->kind;
    f->words[3] = 0;
    return front_capacity(f);
}


API int front_decode(Front *f, uint32_t offset, int length, int reset)
{
    int status = decode(f, offset, length, reset);
    return !f->kind && status > 0 ? pack(f->words, f->parts, f->mode) : status;
}

