// SPDX-License-Identifier: MIT

#include "video_rate.hpp"
#include <R3DSDK.h>

#include <cstdlib>
#include <memory>
#include <new>

namespace {

struct RedRuntime {
    ~RedRuntime() { if (attempted) R3DSDK::FinalizeSdk(); }
    bool attempted = false;
};

struct Clip {
    RedRuntime runtime;
    std::unique_ptr<R3DSDK::Clip> source;
    R3DSDK::ImageProcessingSettings settings{};
    shrimply_video_info_v1 info{};
};

} // namespace

int shrimply_video_open_v1(const char* path, void** out, shrimply_video_info_v1* info) {
    if (!path || !out || !info) return -1;
    const char* runtime = std::getenv("R3DSDK_DIR");
    if (!runtime || runtime[0] != '/') return -2;
    auto clip = std::unique_ptr<Clip>(new (std::nothrow) Clip);
    if (!clip) return -2;
    clip->runtime.attempted = true;
    if (R3DSDK::InitializeSdk(runtime, OPTION_RED_NONE) != R3DSDK::ISInitializeOK) return -2;
    try {
        clip->source = std::make_unique<R3DSDK::Clip>(path);
        if (clip->source->Status() != R3DSDK::LSClipLoaded) return -3;
        clip->info.width = clip->source->Width();
        clip->info.height = clip->source->Height();
        clip->info.frames = clip->source->VideoFrameCount();
        if (!set_video_rate(clip->info, clip->source->VideoAudioFramerate())) return -3;
        clip->source->GetDefaultImageProcessingSettings(clip->settings);
    } catch (...) { return -3; }
    *info = clip->info;
    *out = clip.release();
    return 0;
}

int shrimply_video_read_v1(void* handle, uint64_t index, uint8_t* output, size_t size) {
    auto* clip = static_cast<Clip*>(handle);
    if (!clip || !output || index >= clip->info.frames || clip->info.width > UINT32_MAX / 6 ||
        reinterpret_cast<uintptr_t>(output) % 64 != 0) return -1;
    const uint32_t stride = clip->info.width * 6;
    const uint64_t bytes = uint64_t{stride} * clip->info.height;
    if (bytes == 0 || bytes != size) return -1;
    R3DSDK::VideoDecodeJob job{};
    job.Mode = R3DSDK::DECODE_FULL_RES_PREMIUM;
    job.PixelType = R3DSDK::PixelType_16Bit_RGB_Interleaved;
    job.OutputBuffer = output;
    job.OutputBufferSize = size;
    job.ImageProcessing = &clip->settings;
    try {
        if (clip->source->DecodeVideoFrame(index, job) != R3DSDK::DSDecodeOK) return -3;
    } catch (...) { return -3; }
    return 0;
}

void shrimply_video_close_v1(void* clip) {
    delete static_cast<Clip*>(clip);
}
