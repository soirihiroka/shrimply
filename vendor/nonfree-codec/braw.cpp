// SPDX-License-Identifier: MIT

#include "video_rate.hpp"
#include "BlackmagicRawAPI.h"
#include "BlackmagicRawAPIDispatch.h"

#include <atomic>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <new>

namespace {

struct ReleaseSdkObject {
    void operator()(IUnknown* object) const { object->Release(); }
};

template <typename T>
using SdkPtr = std::unique_ptr<T, ReleaseSdkObject>;

class FrameSink final : public IBlackmagicRawCallback {
public:
    ~FrameSink() { SdkPtr<IBlackmagicRawProcessedImage> discarded(result.exchange(nullptr)); }

    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID iid, LPVOID* out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        const REFIID unknown = IID_IUnknown;
        const REFIID callback = IID_IBlackmagicRawCallback;
        if (std::memcmp(&iid, &unknown, sizeof(iid)) != 0 &&
            std::memcmp(&iid, &callback, sizeof(iid)) != 0) return E_NOINTERFACE;
        *out = static_cast<IBlackmagicRawCallback*>(this);
        AddRef();
        return S_OK;
    }

    ULONG STDMETHODCALLTYPE AddRef() override { return ++references; }
    ULONG STDMETHODCALLTYPE Release() override {
        const ULONG count = --references;
        if (count == 0) delete this;
        return count;
    }

    void ReadComplete(IBlackmagicRawJob*, HRESULT status, IBlackmagicRawFrame* frame) override {
        if (status != S_OK || !frame ||
            frame->SetResourceFormat(blackmagicRawResourceFormatRGBU16) != S_OK ||
            frame->SetResolutionScale(blackmagicRawResolutionScaleFull) != S_OK) return;
        IBlackmagicRawJob* raw = nullptr;
        status = frame->CreateJobDecodeAndProcessFrame(nullptr, nullptr, &raw);
        SdkPtr<IBlackmagicRawJob> job(raw);
        if (status == S_OK && job) job->Submit();
    }

    void ProcessComplete(IBlackmagicRawJob*, HRESULT status, IBlackmagicRawProcessedImage* image) override {
        if (status != S_OK || !image) return;
        image->AddRef();
        SdkPtr<IBlackmagicRawProcessedImage> discarded(result.exchange(image));
    }

    void ReadAudioComplete(IBlackmagicRawJob*, HRESULT, IBlackmagicRawAudioBuffer*) override {}
    void DecodeComplete(IBlackmagicRawJob*, HRESULT) override {}
    void TrimProgress(IBlackmagicRawJob*, float) override {}
    void TrimComplete(IBlackmagicRawJob*, HRESULT) override {}
    void SidecarMetadataParseWarning(IBlackmagicRawClip*, const char*, uint32_t, const char*) override {}
    void SidecarMetadataParseError(IBlackmagicRawClip*, const char*, uint32_t, const char*) override {}
    void PreparePipelineComplete(void*, HRESULT) override {}

    std::atomic<IBlackmagicRawProcessedImage*> result{nullptr};
private:
    std::atomic<ULONG> references{1};
};

struct Clip {
    SdkPtr<IBlackmagicRawFactory> factory;
    SdkPtr<FrameSink> sink;
    SdkPtr<IBlackmagicRaw> decoder;
    SdkPtr<IBlackmagicRawClip> source;
    shrimply_video_info_v1 info{};
};

void release_image(void* owner) {
    static_cast<IBlackmagicRawProcessedImage*>(owner)->Release();
}

} // namespace

int shrimply_video_open_v1(const char* path, void** out, shrimply_video_info_v1* info) {
    if (!path || !out || !info) return -1;
    auto clip = std::unique_ptr<Clip>(new (std::nothrow) Clip);
    if (!clip) return -1;
    const char* runtime = std::getenv("BRAW_RUNTIME_DIR");
    clip->factory.reset(CreateBlackmagicRawFactoryInstanceFromPath(runtime ? runtime : "."));
    if (!clip->factory) return -2;
    IBlackmagicRaw* raw_decoder = nullptr;
    const HRESULT status = clip->factory->CreateCodec(&raw_decoder);
    SdkPtr<IBlackmagicRaw> created(raw_decoder);
    if (status != S_OK || !created) return -2;
    void* decoder = nullptr;
    if (created->QueryInterface(IID_IBlackmagicRaw, &decoder) != S_OK || !decoder) return -2;
    clip->decoder.reset(static_cast<IBlackmagicRaw*>(decoder));
    clip->sink.reset(new (std::nothrow) FrameSink);
    if (!clip->sink || clip->decoder->SetCallback(clip->sink.get()) != S_OK) return -2;
    IBlackmagicRawClip* source = nullptr;
    const HRESULT opened = clip->decoder->OpenClip(path, &source);
    clip->source.reset(source);
    if (opened != S_OK || !clip->source) return -3;
    float rate = 0;
    if (source->GetWidth(&clip->info.width) != S_OK || source->GetHeight(&clip->info.height) != S_OK ||
        source->GetFrameCount(&clip->info.frames) != S_OK || source->GetFrameRate(&rate) != S_OK ||
        !set_video_rate(clip->info, rate)) return -3;
    *info = clip->info;
    *out = clip.release();
    return 0;
}

int shrimply_video_read_v1(void* handle, uint64_t index, shrimply_video_frame_v1* frame) {
    auto* clip = static_cast<Clip*>(handle);
    if (!clip || !frame || index >= clip->info.frames) return -1;
    IBlackmagicRawJob* raw = nullptr;
    const HRESULT status = clip->source->CreateJobReadFrame(index, &raw);
    SdkPtr<IBlackmagicRawJob> job(raw);
    if (status != S_OK || !job || job->Submit() != S_OK || clip->decoder->FlushJobs() != S_OK) return -2;
    SdkPtr<IBlackmagicRawProcessedImage> image(clip->sink->result.exchange(nullptr));
    uint32_t width = 0, height = 0, capacity = 0;
    void* resource = nullptr;
    BlackmagicRawResourceFormat format{};
    BlackmagicRawResourceType type{};
    if (!image || image->GetWidth(&width) != S_OK || image->GetHeight(&height) != S_OK ||
        width != clip->info.width || height != clip->info.height || width == 0 || height == 0 ||
        image->GetResourceType(&type) != S_OK || type != blackmagicRawResourceTypeBufferCPU ||
        image->GetResourceFormat(&format) != S_OK || format != blackmagicRawResourceFormatRGBU16 ||
        image->GetResource(&resource) != S_OK || !resource ||
        image->GetResourceSizeBytes(&capacity) != S_OK || uint64_t{width} * height > capacity / 6) return -3;
    *frame = {static_cast<const uint8_t*>(resource), capacity, width * 6, image.release(), release_image};
    return 0;
}

void shrimply_video_close_v1(void* clip) {
    delete static_cast<Clip*>(clip);
}
