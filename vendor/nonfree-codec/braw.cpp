// SPDX-License-Identifier: MIT

#include "video_rate.hpp"
#include "runtime_path.hpp"
#include "BlackmagicRawAPI.h"

#ifdef _WIN32
#include <windows.h>
#include <oleauto.h>
#elif defined(__APPLE__)
#include <CoreFoundation/CoreFoundation.h>
#include <dlfcn.h>
#else
#include <dlfcn.h>
#endif

#include <atomic>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <new>

namespace {

#ifdef _WIN32
using BrawString = BSTR;
#elif defined(__APPLE__)
using BrawString = CFStringRef;
#else
using BrawString = const char*;
#endif

struct BrawRuntime {
#ifdef _WIN32
    HMODULE library = nullptr;
    ~BrawRuntime() { if (library) FreeLibrary(library); }
#else
    void* library = nullptr;
    ~BrawRuntime() { if (library) dlclose(library); }
#endif

    IBlackmagicRawFactory* factory() {
        using Create = IBlackmagicRawFactory* (*)();
#ifdef _WIN32
        const auto root = runtime_path(L"BRAW_RUNTIME_DIR");
        if (root.empty()) return nullptr;
        const auto file = root / L"BlackmagicRawAPI.dll";
        library = LoadLibraryExW(file.c_str(), nullptr, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
        auto create = library ? reinterpret_cast<Create>(GetProcAddress(library, "CreateBlackmagicRawFactoryInstance")) : nullptr;
#else
        const auto root = runtime_path("BRAW_RUNTIME_DIR");
        if (root.empty()) return nullptr;
#ifdef __APPLE__
        const auto framework = root / "BlackmagicRawAPI.framework";
        auto file = framework / "Versions/A/BlackmagicRawAPI";
        if (!std::filesystem::is_regular_file(file)) file = framework / "BlackmagicRawAPI";
#else
        const auto file = root / "libBlackmagicRawAPI.so";
#endif
        library = dlopen(file.c_str(), RTLD_NOW | RTLD_LOCAL);
        auto create = library ? reinterpret_cast<Create>(dlsym(library, "CreateBlackmagicRawFactoryInstance")) : nullptr;
#endif
        return create ? create() : nullptr;
    }
};

HRESULT open_clip(IBlackmagicRaw& decoder, const char* path, IBlackmagicRawClip** clip) {
#ifdef _WIN32
    const auto wide = std::filesystem::u8path(path).wstring();
    const BSTR name = SysAllocString(wide.c_str());
    if (!name) return E_OUTOFMEMORY;
    const auto status = decoder.OpenClip(name, clip);
    SysFreeString(name);
    return status;
#elif defined(__APPLE__)
    const auto name = CFStringCreateWithCString(nullptr, path, kCFStringEncodingUTF8);
    if (!name) return E_OUTOFMEMORY;
    const auto status = decoder.OpenClip(name, clip);
    CFRelease(name);
    return status;
#else
    return decoder.OpenClip(path, clip);
#endif
}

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
#ifdef _WIN32
        if (!IsEqualIID(iid, __uuidof(IUnknown)) && !IsEqualIID(iid, __uuidof(IBlackmagicRawCallback))) return E_NOINTERFACE;
#else
#ifdef __APPLE__
        const REFIID unknown = CFUUIDGetUUIDBytes(IUnknownUUID);
#else
        const REFIID unknown = IID_IUnknown;
#endif
        const REFIID callback = IID_IBlackmagicRawCallback;
        if (std::memcmp(&iid, &unknown, sizeof(iid)) != 0 &&
            std::memcmp(&iid, &callback, sizeof(iid)) != 0) return E_NOINTERFACE;
#endif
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
    void SidecarMetadataParseWarning(IBlackmagicRawClip*, BrawString, uint32_t, BrawString) override {}
    void SidecarMetadataParseError(IBlackmagicRawClip*, BrawString, uint32_t, BrawString) override {}
    void PreparePipelineComplete(void*, HRESULT) override {}

    std::atomic<IBlackmagicRawProcessedImage*> result{nullptr};
private:
    std::atomic<ULONG> references{1};
};

struct Clip {
    BrawRuntime runtime;
    SdkPtr<IBlackmagicRawFactory> factory;
    SdkPtr<FrameSink> sink;
    SdkPtr<IBlackmagicRaw> decoder;
    SdkPtr<IBlackmagicRawClip> source;
    shrimply_video_info_v1 info{};
};

} // namespace

int shrimply_video_open_v1(const char* path, void** out, shrimply_video_info_v1* info) try {
    if (!path || !out || !info) return -1;
    auto clip = std::unique_ptr<Clip>(new (std::nothrow) Clip);
    if (!clip) return -1;
    clip->factory.reset(clip->runtime.factory());
    if (!clip->factory) return -2;
    IBlackmagicRaw* raw_decoder = nullptr;
    const HRESULT status = clip->factory->CreateCodec(&raw_decoder);
    SdkPtr<IBlackmagicRaw> created(raw_decoder);
    if (status != S_OK || !created) return -2;
    void* decoder = nullptr;
#ifdef _WIN32
    const auto iid = __uuidof(IBlackmagicRaw);
#else
    const auto iid = IID_IBlackmagicRaw;
#endif
    if (created->QueryInterface(iid, &decoder) != S_OK || !decoder) return -2;
    clip->decoder.reset(static_cast<IBlackmagicRaw*>(decoder));
    clip->sink.reset(new (std::nothrow) FrameSink);
    if (!clip->sink || clip->decoder->SetCallback(clip->sink.get()) != S_OK) return -2;
    IBlackmagicRawClip* source = nullptr;
    const HRESULT opened = open_clip(*clip->decoder, path, &source);
    clip->source.reset(source);
    if (opened != S_OK || !clip->source) return -3;
    float rate = 0;
    if (source->GetWidth(&clip->info.width) != S_OK || source->GetHeight(&clip->info.height) != S_OK ||
        source->GetFrameCount(&clip->info.frames) != S_OK || source->GetFrameRate(&rate) != S_OK ||
        !set_video_rate(clip->info, rate)) return -3;
    *info = clip->info;
    *out = clip.release();
    return 0;
} catch (...) { return -3; }

int shrimply_video_read_v1(void* handle, uint64_t index, uint8_t* output, size_t size) {
    auto* clip = static_cast<Clip*>(handle);
    if (!clip || !output || index >= clip->info.frames) return -1;
    IBlackmagicRawJob* raw = nullptr;
    const HRESULT status = clip->source->CreateJobReadFrame(index, &raw);
    SdkPtr<IBlackmagicRawJob> job(raw);
    if (status != S_OK || !job || job->Submit() != S_OK) return -2;
    // The SDK waits for submitted jobs to be released before FlushJobs returns.
    job.reset();
    if (clip->decoder->FlushJobs() != S_OK) return -2;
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
        image->GetResourceSizeBytes(&capacity) != S_OK || uint64_t{width} * height > capacity / 6 ||
        uint64_t{width} * height * 6 != size) return -3;
    std::memcpy(output, resource, size);
    return 0;
}

void shrimply_video_close_v1(void* clip) {
    delete static_cast<Clip*>(clip);
}
