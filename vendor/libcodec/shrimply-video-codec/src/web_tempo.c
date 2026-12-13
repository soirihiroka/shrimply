// SPDX-License-Identifier: LGPL-3.0-or-later
// Stream planar Web Audio channels through the editor's FFmpeg tempo chain.
#include <emscripten.h>
#include <libavfilter/buffersink.h>
#include <libavfilter/buffersrc.h>
#include <libavutil/avstring.h>
#include <libavutil/mem.h>

typedef struct {
    AVFilterGraph *graph;
    AVFilterContext *input, *output;
    AVFrame *frame;
    int rate;
    int64_t pts;
} Tempo;

EMSCRIPTEN_KEEPALIVE void ika_tempo_close(Tempo *tempo) {
    if (!tempo) return;
    av_frame_free(&tempo->frame);
    avfilter_graph_free(&tempo->graph);
    av_free(tempo);
}

EMSCRIPTEN_KEEPALIVE Tempo *ika_tempo_open(int rate, const char *filters) {
    Tempo *tempo = av_mallocz(sizeof(*tempo));
    if (!tempo) return NULL;
    tempo->rate = rate;
    tempo->frame = av_frame_alloc();
    tempo->graph = avfilter_graph_alloc();
    char *spec = av_asprintf(
        "abuffer@source=time_base=1/%d:sample_rate=%d:sample_fmt=fltp:channel_layout=stereo,"
        "%s,aformat=sample_fmts=fltp:sample_rates=%d:channel_layouts=stereo,abuffersink@sink",
        rate, rate, filters, rate);
    int ok = tempo->frame && tempo->graph && spec &&
        avfilter_graph_parse_ptr(tempo->graph, spec, NULL, NULL, NULL) >= 0 &&
        avfilter_graph_config(tempo->graph, NULL) >= 0;
    av_free(spec);
    if (ok) {
        tempo->input = avfilter_graph_get_filter(tempo->graph, "abuffer@source");
        tempo->output = avfilter_graph_get_filter(tempo->graph, "abuffersink@sink");
        if (tempo->input && tempo->output) return tempo;
    }
    ika_tempo_close(tempo);
    return NULL;
}

EM_JS(void, transfer_samples, (int input, uint8_t *left, uint8_t *right, int frames), {
    const plane = ptr => HEAPF32.subarray(ptr >>> 2, (ptr >>> 2) + frames);
    if (input) Module.ikaReadAudio(plane(left), plane(right));
    else Module.ikaWriteAudio(plane(left), plane(right));
});

// A zero-length input flushes any partial window left in the filter.
EMSCRIPTEN_KEEPALIVE int ika_tempo_process(Tempo *tempo, int frames) {
    AVFrame *frame = tempo->frame;
    if (frames) {
        frame->format = AV_SAMPLE_FMT_FLTP;
        frame->sample_rate = tempo->rate;
        frame->ch_layout = (AVChannelLayout)AV_CHANNEL_LAYOUT_STEREO;
        frame->nb_samples = frames;
        frame->pts = tempo->pts;
        tempo->pts += frames;
        int result = av_frame_get_buffer(frame, 0);
        if (result < 0) return result;
        transfer_samples(1, frame->data[0], frame->data[1], frames);
    }
    int result = av_buffersrc_add_frame(tempo->input, frames ? frame : NULL);
    if (result < 0) return result;
    while ((result = av_buffersink_get_frame(tempo->output, frame)) >= 0) {
        transfer_samples(0, frame->data[0], frame->data[1], frame->nb_samples);
        av_frame_unref(frame);
    }
    return result == AVERROR_EOF || result == AVERROR(EAGAIN) ? 0 : result;
}
