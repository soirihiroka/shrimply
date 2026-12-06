// SPDX-License-Identifier: MIT

#include "video_rate.hpp"
#include "runtime_path.hpp"
#include <R3DSDK.h>

#include <algorithm>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <new>

#ifdef SHRIMPLY_RED_CUDA
#include "red_cuda.hpp"
#endif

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
    R3DSDK::VideoDecodeMode mode = R3DSDK::DECODE_FULL_RES_PREMIUM;
#ifdef SHRIMPLY_RED_CUDA
    std::unique_ptr<RedCuda> cuda;
#endif
};

} // namespace

int shrimply_video_open_v1(const char* path, void** out, shrimply_video_info_v1* info) {
    if (!path || !out || !info) return -1;
    auto clip = std::unique_ptr<Clip>(new (std::nothrow) Clip);
    if (!clip) return -2;
#ifdef SHRIMPLY_RED_CUDA
    const int device = select_cuda_device(std::getenv("SHRIMPLY_CODEC_CUDA_UUID"));
    if (device < 0) return -4;
    constexpr auto options = OPTION_RED_CUDA;
#else
    constexpr auto options = OPTION_RED_NONE;
#endif
    try {
#ifdef _WIN32
        const auto runtime = runtime_path(L"R3DSDK_DIR").u8string();
#else
        const auto runtime = runtime_path("R3DSDK_DIR").u8string();
#endif
        if (runtime.empty()) return -2;
        clip->runtime.attempted = true;
        if (R3DSDK::InitializeSdk(runtime.c_str(), options) != R3DSDK::ISInitializeOK) return -2;
        clip->source = std::make_unique<R3DSDK::Clip>(path);
        if (clip->source->Status() != R3DSDK::LSClipLoaded) return -3;
        clip->info.width = clip->source->Width();
        clip->info.height = clip->source->Height();
        clip->info.frames = clip->source->VideoFrameCount();
        if (!set_video_rate(clip->info, clip->source->VideoAudioFramerate())) return -3;
        clip->source->GetDefaultImageProcessingSettings(clip->settings);
        if (const char* preview = std::getenv("SHRIMPLY_RED_PREVIEW"); preview && std::strcmp(preview, "1") == 0) {
            const auto long_edge = std::max(clip->info.width, clip->info.height);
            const uint32_t scale = long_edge >= 5760 ? 4 : 2;
            if (long_edge >= 3840 && clip->info.width % scale == 0 && clip->info.height % scale == 0) {
                clip->mode = scale == 4 ? R3DSDK::DECODE_QUARTER_RES_GOOD : R3DSDK::DECODE_HALF_RES_GOOD;
                clip->info.width /= scale;
                clip->info.height /= scale;
            }
        }
#ifdef SHRIMPLY_RED_CUDA
        clip->cuda = std::make_unique<RedCuda>(device);
        const uint64_t pixels = uint64_t{clip->info.width} * clip->info.height;
        if (pixels == 0 || pixels > SIZE_MAX / 6 || !clip->cuda->open(*clip->source, clip->mode, pixels * 6)) return -4;
#endif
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
    job.Mode = clip->mode;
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

#ifdef SHRIMPLY_RED_CUDA
int shrimply_video_read_cuda_v1(void* handle, uint64_t index, const uint8_t* frame, uint32_t pitch) {
    auto* clip = static_cast<Clip*>(handle);
    if (!clip) return -1;
    try { return clip->cuda->read(*clip->source, clip->settings, clip->info, clip->mode, index, frame, pitch); }
    catch (...) { return -3; }
}
#endif
