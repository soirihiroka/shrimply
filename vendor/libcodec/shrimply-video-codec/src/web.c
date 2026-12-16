// SPDX-License-Identifier: LGPL-3.0-or-later

#include <emscripten.h>
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/common.h>
#include <libavutil/display.h>
#include <libavutil/imgutils.h>
#include <libavutil/log.h>
#include <libavutil/mem.h>
#include <libswscale/swscale.h>
#include <errno.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

// FFmpeg uses synchronous AVIO. Asyncify suspends it while the worker obtains
// a bounded range from a Blob or a remote source.
EM_ASYNC_JS(int, read_range, (int source, double offset, uint8_t *out, int length), {
    try {
        const bytes = await Module.ikaRead(source, offset, length);
        HEAPU8.set(bytes, out);
        return bytes.length;
    } catch (error) {
        Module.ikaReadFailure = String(error);
        return -1;
    }
});

typedef struct {
    AVFormatContext *format;
    AVIOContext *io;
    AVPacket *packet;
    AVCodecContext *decoder;
    AVFrame *decoded;
    SwsContext *scale;
    AVStream *stream;
    int source;
    int eof;
    int64_t position;
    int64_t length;
    int64_t first_pts;
    int64_t duration_us;
    int rotation;
} IkaVideo;

static int read_bytes(void *opaque, uint8_t *out, int length) {
    IkaVideo *video = opaque;
    const int64_t remaining = video->length - video->position;
    if (remaining <= 0)
        return AVERROR_EOF;
    if (length > remaining)
        length = (int)remaining;
    int count = read_range(video->source, (double)video->position, out, length);
    if (count <= 0 || count > length)
        return AVERROR(EIO);
    video->position += count;
    return count;
}

static int64_t seek_bytes(void *opaque, int64_t offset, int whence) {
    IkaVideo *video = opaque;
    whence &= ~AVSEEK_FORCE;
    if (whence == AVSEEK_SIZE)
        return video->length;
    int64_t origin;
    switch (whence) {
    case SEEK_SET: origin = 0; break;
    case SEEK_CUR: origin = video->position; break;
    case SEEK_END: origin = video->length; break;
    default: return AVERROR(EINVAL);
    }
    if (offset < -origin || offset > video->length - origin)
        return AVERROR(EINVAL);
    video->position = origin + offset;
    return video->position;
}

EMSCRIPTEN_KEEPALIVE void ika_video_close(IkaVideo *video) {
    if (!video)
        return;
    sws_freeContext(video->scale);
    av_frame_free(&video->decoded);
    av_packet_free(&video->packet);
    avcodec_free_context(&video->decoder);
    avformat_close_input(&video->format);
    if (video->io) {
        av_freep(&video->io->buffer);
        avio_context_free(&video->io);
    }
    av_free(video);
}

static int is_braw_tag(uint32_t tag) {
    const uint8_t b0 = (uint8_t)(tag & 0xff);
    const uint8_t b1 = (uint8_t)((tag >> 8) & 0xff);
    const uint8_t b2 = (uint8_t)((tag >> 16) & 0xff);
    const uint8_t b3 = (uint8_t)((tag >> 24) & 0xff);
    return b0 == 'b' && b1 == 'r' &&
           ((b2 >= '0' && b2 <= '9') || (b2 >= 'a' && b2 <= 'z') || (b2 >= 'A' && b2 <= 'Z')) &&
           ((b3 >= '0' && b3 <= '9') || (b3 >= 'a' && b3 <= 'z') || (b3 >= 'A' && b3 <= 'Z'));
}

EMSCRIPTEN_KEEPALIVE IkaVideo *ika_video_open(int source, double length) {
    // Browser stderr reports even informational custom I/O notices as errors.
    av_log_set_level(AV_LOG_WARNING);
    const int io_bytes = 64 * 1024;
    IkaVideo *video = av_mallocz(sizeof(*video));
    if (!video)
        return NULL;
    video->source = source;
    video->length = (int64_t)length;
    video->format = avformat_alloc_context();
    uint8_t *buffer = av_malloc(io_bytes);
    if (!video->format || !buffer) {
        av_free(buffer);
        goto fail;
    }
    video->io = avio_alloc_context(buffer, io_bytes, 0, video, read_bytes, NULL, seek_bytes);
    if (!video->io) {
        av_free(buffer);
        goto fail;
    }
    video->format->pb = video->io;
    video->format->flags |= AVFMT_FLAG_CUSTOM_IO;
    video->format->probesize = 4 * 1024 * 1024;
    video->format->max_streams = 16;
    video->format->max_index_size = 2 * 1024 * 1024;
    video->format->format_whitelist = av_strdup("mov,matroska,webm,avi,mpegts,mpeg,flv,ogg,asf,ivf,gif,apng,mxf,nut,dv");
    video->format->protocol_whitelist = av_strdup("none");
    if (avformat_open_input(&video->format, NULL, NULL, NULL) < 0 ||
        avformat_find_stream_info(video->format, NULL) < 0)
        goto fail;

    for (unsigned index = 0; index < video->format->nb_streams; ++index) {
        AVStream *stream = video->format->streams[index];
        if (video->stream == NULL && stream->codecpar->codec_type == AVMEDIA_TYPE_VIDEO &&
            !(stream->disposition & AV_DISPOSITION_ATTACHED_PIC))
            video->stream = stream;
        else
            stream->discard = AVDISCARD_ALL;
    }
    if (!video->stream)
        goto fail;
    AVCodecParameters *parameters = video->stream->codecpar;
    const int64_t max_pixels = is_braw_tag(parameters->codec_tag) ? (int64_t)32 * 1024 * 1024 : (int64_t)4096 * 2160;
    if (parameters->width <= 0 || parameters->height <= 0 ||
        (int64_t)parameters->width * parameters->height > max_pixels)
        goto fail;
    video->first_pts = video->stream->start_time == AV_NOPTS_VALUE ? 0 : video->stream->start_time;
    video->duration_us = video->stream->duration > 0
        ? av_rescale_q(video->stream->duration, video->stream->time_base, AV_TIME_BASE_Q)
        : video->format->duration;
    if (video->duration_us <= 0 && parameters->codec_id == AV_CODEC_ID_APNG) {
        AVPacket *packet = av_packet_alloc();
        if (!packet)
            goto fail;
        int64_t duration = 0;
        int status = 0;
        for (unsigned count = 0; count <= 65536; ++count) {
            status = av_read_frame(video->format, packet);
            if (status < 0)
                break;
            int64_t pts = packet->pts == AV_NOPTS_VALUE ? duration : packet->pts;
            duration = FFMAX(duration, av_sat_add64(pts, packet->duration));
            av_packet_unref(packet);
        }
        av_packet_free(&packet);
        if (status != AVERROR_EOF || av_seek_frame(video->format, video->stream->index,
                                                 video->first_pts, AVSEEK_FLAG_BACKWARD) < 0)
            goto fail;
        video->duration_us = av_rescale_q(duration, video->stream->time_base, AV_TIME_BASE_Q);
    }
    if (video->duration_us <= 0)
        goto fail;
    const AVPacketSideData *matrix = av_packet_side_data_get(
        parameters->coded_side_data, parameters->nb_coded_side_data, AV_PKT_DATA_DISPLAYMATRIX);
    if (matrix && matrix->size >= 9 * sizeof(int32_t)) {
        const double degrees = av_display_rotation_get((const int32_t *)matrix->data);
        if (isfinite(degrees))
            video->rotation = ((int)lround(-degrees / 90.0) * 90 + 360) % 360;
    }
    video->packet = av_packet_alloc();
    video->decoded = av_frame_alloc();
    if (video->packet && video->decoded)
        return video;
fail:
    ika_video_close(video);
    return NULL;
}

EMSCRIPTEN_KEEPALIVE int ika_video_has_audio(const IkaVideo *v) {
    return av_find_best_stream(v->format, AVMEDIA_TYPE_AUDIO, -1, -1, NULL, 0) >= 0;
}
EMSCRIPTEN_KEEPALIVE int ika_video_width(const IkaVideo *v) { return v->stream->codecpar->width; }
EMSCRIPTEN_KEEPALIVE int ika_video_height(const IkaVideo *v) { return v->stream->codecpar->height; }
EMSCRIPTEN_KEEPALIVE int ika_video_rotation(const IkaVideo *v) { return v->rotation; }
EMSCRIPTEN_KEEPALIVE double ika_video_duration(const IkaVideo *v) { return (double)v->duration_us; }
EMSCRIPTEN_KEEPALIVE const char *ika_video_codec(const IkaVideo *v) {
    return avcodec_get_name(v->stream->codecpar->codec_id);
}
EMSCRIPTEN_KEEPALIVE int ika_video_prores_depth(const IkaVideo *v) {
    const AVCodecParameters *parameters = v->stream->codecpar;
    if (parameters->codec_id != AV_CODEC_ID_PRORES)
        return 0;
    switch (parameters->codec_tag) {
    case MKTAG('a', 'p', '4', 'h'):
    case MKTAG('a', 'p', '4', 'x'):
        return 12;
    default:
        return 10;
    }
}
EMSCRIPTEN_KEEPALIVE int ika_video_is_braw(const IkaVideo *v) {
    return is_braw_tag(v->stream->codecpar->codec_tag);
}
EMSCRIPTEN_KEEPALIVE int ika_video_premultiplied(const IkaVideo *v) {
    return v->stream->codecpar->alpha_mode == AVALPHA_MODE_PREMULTIPLIED;
}
EMSCRIPTEN_KEEPALIVE const uint8_t *ika_video_config(const IkaVideo *v) { return v->stream->codecpar->extradata; }
EMSCRIPTEN_KEEPALIVE int ika_video_config_size(const IkaVideo *v) { return v->stream->codecpar->extradata_size; }

static double presentation_us(const IkaVideo *video, int64_t pts) {
    if (pts == AV_NOPTS_VALUE)
        return NAN;
    return (double)av_rescale_q(pts - video->first_pts, video->stream->time_base, AV_TIME_BASE_Q);
}

static int64_t seek_timestamp(const IkaVideo *video, double microseconds) {
    // Rounding up can skip the containing frame when the next tick is a keyframe.
    const int64_t position = av_rescale_q_rnd((int64_t)microseconds, AV_TIME_BASE_Q,
                                              video->stream->time_base, AV_ROUND_DOWN);
    if (position > INT64_MAX - FFMAX(video->first_pts, 0))
        return AV_NOPTS_VALUE;
    return video->first_pts + position;
}

EMSCRIPTEN_KEEPALIVE int ika_video_can_advance(const IkaVideo *video, double previous, double target) {
    const int64_t end = seek_timestamp(video, target);
    if (end == AV_NOPTS_VALUE)
        return 0;
    const AVIndexEntry *entry = avformat_index_get_entry_from_timestamp(
        video->stream, end, AVSEEK_FLAG_BACKWARD);
    return entry && presentation_us(video, entry->timestamp) > previous;
}

EMSCRIPTEN_KEEPALIVE int ika_video_seek(IkaVideo *video, double microseconds) {
    const int64_t position = seek_timestamp(video, microseconds);
    if (position == AV_NOPTS_VALUE)
        return AVERROR(EINVAL);
    const int result = av_seek_frame(video->format, video->stream->index, position, AVSEEK_FLAG_BACKWARD);
    if (result >= 0) {
        av_packet_unref(video->packet);
        video->eof = 0;
        if (video->decoder)
            avcodec_flush_buffers(video->decoder);
    }
    return result;
}

EMSCRIPTEN_KEEPALIVE int ika_video_packet(IkaVideo *video) {
    av_packet_unref(video->packet);
    int result;
    while ((result = av_read_frame(video->format, video->packet)) >= 0) {
        if (video->packet->stream_index == video->stream->index)
            return 1;
        av_packet_unref(video->packet);
    }
    return result == AVERROR_EOF ? 0 : result;
}

EMSCRIPTEN_KEEPALIVE double ika_packet_time(const IkaVideo *v) {
    int64_t pts = v->packet->pts;
    if (pts == AV_NOPTS_VALUE &&
        (v->stream->codecpar->codec_id == AV_CODEC_ID_PRORES || is_braw_tag(v->stream->codecpar->codec_tag)))
        pts = v->packet->dts;
    return presentation_us(v, pts);
}
EMSCRIPTEN_KEEPALIVE const uint8_t *ika_packet_data(const IkaVideo *v) { return v->packet->data; }
EMSCRIPTEN_KEEPALIVE int ika_packet_size(const IkaVideo *v) { return v->packet->size; }
EMSCRIPTEN_KEEPALIVE int ika_packet_key(const IkaVideo *v) { return !!(v->packet->flags & AV_PKT_FLAG_KEY); }

EMSCRIPTEN_KEEPALIVE int ika_video_software(IkaVideo *video) {
    if (video->decoder)
        return 0;
    const AVCodecParameters *parameters = video->stream->codecpar;
    const AVCodec *codec = avcodec_find_decoder(parameters->codec_id);
    if (!codec)
        return AVERROR_DECODER_NOT_FOUND;
    AVCodecContext *decoder = avcodec_alloc_context3(codec);
    if (!decoder)
        return AVERROR(ENOMEM);
    int result = avcodec_parameters_to_context(decoder, parameters);
    if (result >= 0) {
        decoder->max_pixels = 4096 * 2160;
        decoder->thread_count = 1;
        decoder->pkt_timebase = video->stream->time_base;
        result = avcodec_open2(decoder, codec, NULL);
    }
    if (result < 0)
        avcodec_free_context(&decoder);
    else
        video->decoder = decoder;
    return result;
}

EMSCRIPTEN_KEEPALIVE int ika_video_decode(IkaVideo *video) {
    if (!video->decoder)
        return AVERROR_DECODER_NOT_FOUND;
    av_frame_unref(video->decoded);
    for (;;) {
        int outcome = avcodec_receive_frame(video->decoder, video->decoded);
        if (outcome >= 0)
            return 1;
        if (outcome == AVERROR_EOF)
            return 0;
        if (outcome != AVERROR(EAGAIN) || video->eof)
            return outcome;
        outcome = ika_video_packet(video);
        if (outcome < 0)
            return outcome;
        video->eof = outcome == 0;
        outcome = avcodec_send_packet(video->decoder, video->eof ? NULL : video->packet);
        av_packet_unref(video->packet);
        if (outcome < 0)
            return outcome;
    }
}

EMSCRIPTEN_KEEPALIVE AVFrame *ika_frame_retain(const IkaVideo *v) { return av_frame_clone(v->decoded); }
EMSCRIPTEN_KEEPALIVE void ika_frame_release(AVFrame *frame) { av_frame_free(&frame); }
EMSCRIPTEN_KEEPALIVE double ika_frame_time(const IkaVideo *v, const AVFrame *frame) {
    return presentation_us(v, frame->best_effort_timestamp);
}
// Match libswscale's BT.601 default when the stream omits the matrix.
// The shader reads four chroma samples per word. Other layouts and color
// spaces stay on the general swscale path.
EMSCRIPTEN_KEEPALIVE int ika_frame_i420(IkaVideo *video, const AVFrame *frame, uint8_t *bytes, int capacity) {
    if (frame->width != ika_video_width(video) || frame->height != ika_video_height(video))
        return AVERROR_INVALIDDATA;
    if (frame->format != AV_PIX_FMT_YUV420P || frame->width % 8 || frame->height % 2 ||
        (frame->flags & AV_FRAME_FLAG_INTERLACED) ||
        (frame->colorspace != AVCOL_SPC_BT709 && frame->colorspace != AVCOL_SPC_BT470BG &&
         frame->colorspace != AVCOL_SPC_SMPTE170M && frame->colorspace != AVCOL_SPC_UNSPECIFIED) ||
        (frame->color_primaries != AVCOL_PRI_BT709 && frame->color_primaries != AVCOL_PRI_BT470BG &&
         frame->color_primaries != AVCOL_PRI_SMPTE170M && frame->color_primaries != AVCOL_PRI_UNSPECIFIED) ||
        (frame->color_trc != AVCOL_TRC_BT709 && frame->color_trc != AVCOL_TRC_SMPTE170M &&
         frame->color_trc != AVCOL_TRC_UNSPECIFIED))
        return 0;
    if (capacity < 16)
        return AVERROR(ENOMEM);
    uint32_t header[] = {frame->width, frame->height, frame->height,
                         4u | (frame->color_range == AVCOL_RANGE_JPEG) | ((frame->colorspace != AVCOL_SPC_BT709) << 1)};
    memcpy(bytes, header, sizeof(header));
    int size = av_image_copy_to_buffer(bytes + 16, capacity - 16, (const uint8_t *const *)frame->data,
                                       frame->linesize, frame->format, frame->width, frame->height, 1);
    return size < 0 ? size : size + 16;
}

EMSCRIPTEN_KEEPALIVE int ika_frame_rgba(IkaVideo *video, const AVFrame *frame, uint8_t *bytes, int capacity) {
    if (frame->width != ika_video_width(video) || frame->height != ika_video_height(video))
        return AVERROR_INVALIDDATA;
    const int stride = frame->width * 4;
    if (capacity < stride * frame->height)
        return AVERROR(ENOMEM);
    if (!video->scale)
        video->scale = sws_alloc_context();
    if (!video->scale)
        return AVERROR(ENOMEM);
    AVFrame *rgba = av_frame_alloc();
    if (!rgba)
        return AVERROR(ENOMEM);
    rgba->format = AV_PIX_FMT_RGBA;
    rgba->width = frame->width;
    rgba->height = frame->height;
    rgba->color_range = AVCOL_RANGE_JPEG;
    rgba->flags = frame->flags & (AV_FRAME_FLAG_INTERLACED | AV_FRAME_FLAG_TOP_FIELD_FIRST);
    int result = sws_scale_frame(video->scale, rgba, frame);
    if (result >= 0) {
        for (int row = 0; row < rgba->height; ++row)
            memcpy(bytes + row * stride, rgba->data[0] + row * rgba->linesize[0], stride);
    }
    av_frame_free(&rgba);
    return result;
}
