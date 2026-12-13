// SPDX-License-Identifier: LGPL-3.0-or-later
// WebCodecs supplies compressed packets. AVIO writes into a File System Access transaction.
#include <emscripten.h>
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/mem.h>
#include <libavutil/intreadwrite.h>

EM_JS(int, output_bytes, (const uint8_t *data, int size), {
    Module.ikaWrite(HEAPU8.slice(data, data + size));
    return size;
});

static int write_packet(void *opaque, const uint8_t *data, int size) {
    return output_bytes(data, size);
}

EM_JS(double, position_output, (double offset, int whence), {
    if (whence !== 0) return -1;
    return Module.ikaPosition = offset;
});

static int64_t seek_output(void *opaque, int64_t offset, int whence) {
    return position_output(offset, whence);
}

EMSCRIPTEN_KEEPALIVE void ika_mux_close(AVFormatContext *format) {
    if (!format) return;
    if (format->pb) {
        av_freep(&format->pb->buffer);
        avio_context_free(&format->pb);
    }
    avformat_free_context(format);
}

EMSCRIPTEN_KEEPALIVE AVFormatContext *ika_mux_open(int width, int height, int audio) {
    AVFormatContext *format = NULL;
    if (avformat_alloc_output_context2(&format, NULL, "webm", NULL) < 0) return NULL;
    if (width) {
        AVStream *video = avformat_new_stream(format, NULL);
        if (!video) goto fail;
        video->time_base = AV_TIME_BASE_Q;
        video->codecpar->codec_type = AVMEDIA_TYPE_VIDEO;
        video->codecpar->codec_id = AV_CODEC_ID_VP8;
        video->codecpar->width = width;
        video->codecpar->height = height;
    }
    if (audio) {
        AVStream *sound = avformat_new_stream(format, NULL);
        if (!sound) goto fail;
        sound->time_base = AV_TIME_BASE_Q;
        AVCodecParameters *par = sound->codecpar;
        par->codec_type = AVMEDIA_TYPE_AUDIO;
        par->codec_id = AV_CODEC_ID_OPUS;
        par->sample_rate = 48000;
        av_channel_layout_default(&par->ch_layout, 2);
        par->extradata_size = 19;
        par->extradata = av_mallocz(par->extradata_size + AV_INPUT_BUFFER_PADDING_SIZE);
        if (!par->extradata) goto fail;
        memcpy(par->extradata, "OpusHead\x01\x02\x38\x01\x80\xbb", 14);
        par->initial_padding = 312;
    }
    const int capacity = 65536;
    unsigned char *buffer = av_malloc(capacity);
    if (!buffer) goto fail;
    format->pb = avio_alloc_context(buffer, capacity, 1, NULL, NULL, write_packet, seek_output);
    if (!format->pb) {
        av_free(buffer);
        goto fail;
    }
    if (avformat_write_header(format, NULL) < 0) goto fail;
    return format;
fail:
    ika_mux_close(format);
    return NULL;
}

EMSCRIPTEN_KEEPALIVE int ika_mux_packet(AVFormatContext *format, int index, int key,
                                        const uint8_t *data, int size, double pts, double duration,
                                        double audio_samples) {
    AVPacket packet = {0};
    packet.pts = packet.dts = pts;
    packet.duration = duration;
    packet.stream_index = index;
    packet.flags = key ? AV_PKT_FLAG_KEY : 0;
    packet.data = (uint8_t *)data;
    packet.size = size;
    AVStream *stream = format->streams[index];
    av_packet_rescale_ts(&packet, AV_TIME_BASE_Q, stream->time_base);
    const AVCodecParameters *par = stream->codecpar;
    if (par->codec_type == AVMEDIA_TYPE_AUDIO) {
        // WebCodecs timestamps the first Opus packet at zero. Matroska adds
        // CodecDelay to packet timestamps, and needs the final discard in samples.
        AVRational samples = {1, par->sample_rate};
        // Opus has variable packet lengths. Leave codecpar.frame_size unset so
        // avformat does not replace a zero-length trailing packet with 20 ms.
        const int frame_samples = 960;
        const int64_t start = av_rescale_q(pts, AV_TIME_BASE_Q, samples);
        const int64_t remaining = (int64_t)audio_samples + par->initial_padding - start;
        if (remaining <= 0) return 0;
        packet.pts -= av_rescale_q(par->initial_padding, samples, stream->time_base);
        packet.dts = packet.pts;
        const int64_t end = FFMIN(start + frame_samples, (int64_t)audio_samples);
        packet.duration = FFMAX(0, av_rescale_q(end, samples, stream->time_base) -
                                  av_rescale_q(start, samples, stream->time_base));
        if (remaining < frame_samples) {
            uint8_t *skip = av_packet_new_side_data(&packet, AV_PKT_DATA_SKIP_SAMPLES, 10);
            if (!skip) return AVERROR(ENOMEM);
            memset(skip, 0, 10);
            AV_WL32(skip + 4, frame_samples - remaining);
        }
    }
    return av_interleaved_write_frame(format, &packet);
}

EMSCRIPTEN_KEEPALIVE int ika_mux_finish(AVFormatContext *format) {
    return av_write_trailer(format);
}
