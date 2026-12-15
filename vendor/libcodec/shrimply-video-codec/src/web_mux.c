// SPDX-License-Identifier: LGPL-3.0-or-later
// One FFmpeg instance per export worker. AVIO writes into a seekable browser transaction.
#include <emscripten.h>
#include <libavcodec/avcodec.h>
#include <libavcodec/codec_desc.h>
#include <libavformat/avformat.h>
#include <libavutil/intreadwrite.h>
#include <libavutil/mem.h>
#include <libavutil/opt.h>
#include <libavutil/pixdesc.h>
#include <libswscale/swscale.h>

static AVFormatContext *format;
static AVCodecContext *video, *audio;
static AVStream *picture, *sound;
static struct SwsContext *scaler;
static AVFrame *frame;
static AVPacket *packet;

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

EMSCRIPTEN_KEEPALIVE const char *ika_mux_error(int error) {
    static char detail[AV_ERROR_MAX_STRING_SIZE];
    av_strerror(error, detail, sizeof(detail));
    return detail;
}

EMSCRIPTEN_KEEPALIVE int ika_mux_open(const char *name) {
    int ret = avformat_alloc_output_context2(&format, NULL, name, NULL);
    if (ret < 0) return ret;
    frame = av_frame_alloc();
    packet = av_packet_alloc();
    const int capacity = 65536;
    unsigned char *buffer = av_malloc(capacity);
    if (!frame || !packet || !buffer) return AVERROR(ENOMEM);
    format->pb = avio_alloc_context(buffer, capacity, 1, NULL, NULL, write_packet, seek_output);
    if (!format->pb) return AVERROR(ENOMEM);
    format->strict_std_compliance = FF_COMPLIANCE_EXPERIMENTAL;
    return 0;
}

static int open_encoder(AVCodecContext *ctx, AVStream *stream, const char *settings) {
    AVDictionary *options = NULL;
    ctx->thread_count = 1;
    if (format->oformat->flags & AVFMT_GLOBALHEADER) ctx->flags |= AV_CODEC_FLAG_GLOBAL_HEADER;
    int ret = av_dict_parse_string(&options, settings, "=", ";", 0);
    if (ret >= 0) ret = avcodec_open2(ctx, ctx->codec, &options);
    if (ret >= 0 && av_dict_count(options)) ret = AVERROR_OPTION_NOT_FOUND;
    av_dict_free(&options);
    if (ret < 0) return ret;
    stream->time_base = ctx->time_base;
    return avcodec_parameters_from_context(stream->codecpar, ctx);
}

static void set_video_tag(void) {
    if (picture->codecpar->codec_id == AV_CODEC_ID_HEVC) {
        const char *mux = format->oformat->name;
        if (!strcmp(mux, "avi")) picture->codecpar->codec_tag = MKTAG('H','E','V','C');
        if (!strcmp(mux, "mp4") || !strcmp(mux, "mov"))
            picture->codecpar->codec_tag = MKTAG('h','v','c','1');
    }
}

// WebCodecs provides the container configuration record with its first chunk.
EMSCRIPTEN_KEEPALIVE int ika_mux_webcodecs(const char *name, int width, int height, int num, int den) {
    const AVCodecDescriptor *desc = avcodec_descriptor_get_by_name(name);
    if (!desc || desc->type != AVMEDIA_TYPE_VIDEO) return AVERROR(EINVAL);
    picture = avformat_new_stream(format, NULL);
    if (!picture) return AVERROR(ENOMEM);
    picture->avg_frame_rate = (AVRational){num, den};
    picture->time_base = av_inv_q(picture->avg_frame_rate);
    AVCodecParameters *par = picture->codecpar;
    par->codec_id = desc->id;
    par->codec_type = AVMEDIA_TYPE_VIDEO;
    par->width = width;
    par->height = height;
    par->format = AV_PIX_FMT_YUV420P;
    set_video_tag();
    return picture->index;
}

EMSCRIPTEN_KEEPALIVE int ika_mux_video(const char *name, const char *pixel, int width, int height,
                                      int num, int den, const char *settings) {
    const AVCodec *codec = avcodec_find_encoder_by_name(name);
    if (!codec) return AVERROR_ENCODER_NOT_FOUND;
    picture = avformat_new_stream(format, NULL);
    video = avcodec_alloc_context3(codec);
    if (!video || !picture) return AVERROR(ENOMEM);
    picture->avg_frame_rate = video->framerate = (AVRational){num, den};
    video->time_base = av_inv_q(video->framerate);
    video->width = width;
    video->height = height;
    video->pix_fmt = av_get_pix_fmt(pixel);
    if (video->pix_fmt != AV_PIX_FMT_PAL8) {
        scaler = sws_getContext(width, height, AV_PIX_FMT_RGBA, width, height,
                                video->pix_fmt, SWS_BILINEAR, NULL, NULL, NULL);
        if (!scaler) return AVERROR(EINVAL);
        if (!(av_pix_fmt_desc_get(video->pix_fmt)->flags & AV_PIX_FMT_FLAG_RGB)) {
            video->colorspace = AVCOL_SPC_BT709;
            video->color_primaries = AVCOL_PRI_BT709;
            video->color_trc = AVCOL_TRC_BT709;
            video->color_range = AVCOL_RANGE_MPEG;
            const int *matrix = sws_getCoefficients(SWS_CS_ITU709);
            int ret = sws_setColorspaceDetails(scaler, matrix, 1, matrix, 0, 0, 1<<16, 1<<16);
            if (ret < 0) return ret;
        }
    }
    int ret = open_encoder(video, picture, settings);
    if (ret >= 0) set_video_tag();
    return ret;
}

EMSCRIPTEN_KEEPALIVE int ika_mux_audio(const char *name, int rate, int bitrate, const char *settings,
                                      int aac_config) {
    sound = avformat_new_stream(format, NULL);
    if (!sound) return AVERROR(ENOMEM);
    sound->time_base = (AVRational){1, rate};
    if (aac_config) {
        // Shrimply AAC supplies encoded access units and AudioSpecificConfig.
        AVCodecParameters *par = sound->codecpar;
        par->codec_type = AVMEDIA_TYPE_AUDIO;
        par->codec_id = AV_CODEC_ID_AAC;
        par->profile = AV_PROFILE_AAC_LOW;
        par->bit_rate = bitrate;
        par->sample_rate = rate;
        par->initial_padding = par->frame_size = 1024;
        av_channel_layout_default(&par->ch_layout, 2);
        par->extradata = av_mallocz(2 + AV_INPUT_BUFFER_PADDING_SIZE);
        if (!par->extradata) return AVERROR(ENOMEM);
        par->extradata_size = 2;
        AV_WB16(par->extradata, aac_config);
        return par->frame_size;
    }
    const AVCodec *codec = avcodec_find_encoder_by_name(name);
    if (!codec) return AVERROR_ENCODER_NOT_FOUND;
    audio = avcodec_alloc_context3(codec);
    if (!audio) return AVERROR(ENOMEM);
    av_channel_layout_default(&audio->ch_layout, 2);
    audio->sample_rate = rate;
    audio->time_base = sound->time_base;
    switch (codec->id) {
    case AV_CODEC_ID_PCM_S16LE: case AV_CODEC_ID_FLAC:
        audio->sample_fmt = AV_SAMPLE_FMT_S16;
        break;
    default:
        audio->sample_fmt = codec->id == AV_CODEC_ID_OPUS ? AV_SAMPLE_FMT_FLT : AV_SAMPLE_FMT_FLTP;
        audio->bit_rate = bitrate;
    }
    int ret = open_encoder(audio, sound, settings);
    if (ret < 0) return ret;
    return audio->frame_size ? audio->frame_size : 4096;
}

EMSCRIPTEN_KEEPALIVE int ika_mux_subtitle(const char *language, const char *header) {
    AVStream *stream = avformat_new_stream(format, NULL);
    if (!stream) return AVERROR(ENOMEM);
    stream->time_base = (AVRational){1, 1000};
    if (*language) av_dict_set(&stream->metadata, "language", language, 0);
    if (*header) {
        const AVCodec *codec = avcodec_find_encoder(AV_CODEC_ID_MOV_TEXT);
        if (!codec) return AVERROR_ENCODER_NOT_FOUND;
        AVCodecContext *ctx = avcodec_alloc_context3(codec);
        if (!ctx) return AVERROR(ENOMEM);
        ctx->time_base = stream->time_base;
        ctx->subtitle_header = (uint8_t *)av_strdup(header);
        if (!ctx->subtitle_header) return AVERROR(ENOMEM);
        ctx->subtitle_header_size = strlen(header);
        int ret = open_encoder(ctx, stream, "");
        avcodec_free_context(&ctx);
        if (ret < 0) return ret;
    } else {
        stream->codecpar->codec_type = AVMEDIA_TYPE_SUBTITLE;
        stream->codecpar->codec_id = !strcmp(format->oformat->name,"webm")
            ? AV_CODEC_ID_WEBVTT : AV_CODEC_ID_SUBRIP;
    }
    return stream->index;
}

EMSCRIPTEN_KEEPALIVE int ika_mux_start(int repeat, const uint8_t *description, int size) {
    if (size) {
        AVCodecParameters *par = picture->codecpar;
        par->extradata = av_mallocz(size + AV_INPUT_BUFFER_PADDING_SIZE);
        if (!par->extradata) return AVERROR(ENOMEM);
        par->extradata_size = size;
        memcpy(par->extradata, description, size);
    }
    if (!strcmp(format->oformat->name,"apng")) av_opt_set_int(format->priv_data,"plays",repeat ? 0 : 1,0);
    if (!strcmp(format->oformat->name,"gif")) av_opt_set_int(format->priv_data,"loop",repeat ? 0 : -1,0);
    return avformat_write_header(format, NULL);
}

static int write_encoded(AVStream *stream, AVRational time_base) {
    packet->stream_index = stream->index;
    av_packet_rescale_ts(packet, time_base, stream->time_base);
    return av_interleaved_write_frame(format, packet);
}

EMSCRIPTEN_KEEPALIVE int ika_mux_packet(int index, uint8_t *data, int size, double start, double duration, int key, double dts) {
    AVStream *stream = index < 0 ? sound : format->streams[index];
    int ret = av_new_packet(packet, size);
    if (ret < 0) return ret;
    memcpy(packet->data, data, size);
    packet->pts = start;
    packet->dts = dts;
    packet->duration = duration;
    if (key) packet->flags = AV_PKT_FLAG_KEY;
    if (stream == picture) return write_encoded(stream, av_inv_q(picture->avg_frame_rate));
    if (index < 0 && (start < 0 || duration < sound->codecpar->frame_size)) {
        uint8_t *skip = av_packet_new_side_data(packet, AV_PKT_DATA_SKIP_SAMPLES, 10);
        if (!skip) return AVERROR(ENOMEM);
        memset(skip, 0, 10);
        AV_WL32(skip, start < 0 ? (int)-start : 0);
        AV_WL32(skip + 4, sound->codecpar->frame_size - (int)duration);
    }
    return write_encoded(stream, (AVRational){1, index < 0 ? sound->codecpar->sample_rate : 1000});
}

static int encode(AVCodecContext *ctx, AVStream *stream, AVFrame *input) {
    int ret = avcodec_send_frame(ctx, input);
    if (input) av_frame_unref(input);
    if (ret < 0) return ret;
    while ((ret = avcodec_receive_packet(ctx, packet)) >= 0) {
        if (ctx == video && !packet->duration) packet->duration = 1;
        ret = write_encoded(stream, ctx->time_base);
        if (ret < 0) return ret;
    }
    return ret == AVERROR(EAGAIN) || ret == AVERROR_EOF ? 0 : ret;
}

EMSCRIPTEN_KEEPALIVE int ika_mux_picture(const uint8_t *data, int index) {
    frame->format = video->pix_fmt;
    frame->width = video->width;
    frame->height = video->height;
    frame->pts = index;
    frame->duration = 1;
    int ret = av_frame_get_buffer(frame, 0);
    if (ret < 0) return ret;
    if (video->pix_fmt == AV_PIX_FMT_PAL8) {
        for (int y = 0; y < video->height; y++)
            memcpy(frame->data[0] + y * frame->linesize[0], data + y * video->width, video->width);
        memcpy(frame->data[1], data + video->width * video->height, AVPALETTE_SIZE);
    } else {
        const uint8_t *planes[4] = {data};
        int strides[4] = {video->width * 4};
        ret = sws_scale(scaler, planes, strides, 0, video->height, frame->data, frame->linesize);
        if (ret < 0) return ret;
    }
    return encode(video, picture, frame);
}

EMSCRIPTEN_KEEPALIVE int ika_mux_samples(const float *input, int count, double start) {
    frame->format = audio->sample_fmt;
    frame->sample_rate = audio->sample_rate;
    frame->ch_layout = audio->ch_layout;
    frame->nb_samples = count;
    frame->pts = start;
    int ret = av_frame_get_buffer(frame, 0);
    if (ret < 0) return ret;
    for (int i = 0; i < count * 2; i++) {
        float sample = av_clipf(input[i], -1, 1);
        if (audio->sample_fmt == AV_SAMPLE_FMT_FLTP)
            ((float *)frame->data[i%2])[i/2] = sample;
        else if (audio->sample_fmt == AV_SAMPLE_FMT_FLT)
            ((float *)frame->data[0])[i] = sample;
        else
            ((int16_t *)frame->data[0])[i] = lrintf(sample * INT16_MAX);
    }
    return encode(audio, sound, frame);
}

EMSCRIPTEN_KEEPALIVE int ika_mux_finish(void) {
    int ret = video ? encode(video, picture, NULL) : 0;
    if (ret >= 0 && audio) ret = encode(audio, sound, NULL);
    if (ret >= 0) ret = av_write_trailer(format);
    return ret;
}
