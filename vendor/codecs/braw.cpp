// SPDX-License-Identifier: MIT

#include "BlackmagicRawAPI.h"
#include "BlackmagicRawAPIDispatch.h"

#include <atomic>
#include <cstdio>
#include <cstring>
#include <memory>
#include <new>
#include <vector>

namespace {

struct ReleaseSdkObject {
    void operator()(IUnknown* object) const { object->Release(); }
};

template <typename T>
using SdkPtr = std::unique_ptr<T, ReleaseSdkObject>;

class FrameWriter final : public IBlackmagicRawCallback {
public:
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID iid, LPVOID* result) override {
        if (!result) {
            return E_POINTER;
        }
        *result = nullptr;
        const REFIID unknown_id = IID_IUnknown;
        const REFIID callback_id = IID_IBlackmagicRawCallback;
        if (std::memcmp(&iid, &unknown_id, sizeof(iid)) != 0 &&
            std::memcmp(&iid, &callback_id, sizeof(iid)) != 0) {
            return E_NOINTERFACE;
        }
        *result = static_cast<IBlackmagicRawCallback*>(this);
        AddRef();
        return S_OK;
    }

    ULONG STDMETHODCALLTYPE AddRef() override { return ++references; }

    ULONG STDMETHODCALLTYPE Release() override {
        const ULONG count = --references;
        if (count == 0) {
            delete this;
        }
        return count;
    }

    void ReadComplete(IBlackmagicRawJob* job, HRESULT status, IBlackmagicRawFrame* frame) override {
        SdkPtr<IBlackmagicRawJob> read(job);
        IBlackmagicRawJob* decode_job = nullptr;
        if (status != S_OK || !frame ||
            frame->SetResourceFormat(blackmagicRawResourceFormatRGBU16) != S_OK ||
            frame->SetResolutionScale(blackmagicRawResolutionScaleFull) != S_OK ||
            frame->CreateJobDecodeAndProcessFrame(nullptr, nullptr, &decode_job) != S_OK ||
            !decode_job) {
            return;
        }
        if (decode_job->Submit() != S_OK) {
            decode_job->Release();
        }
    }

    void ProcessComplete(IBlackmagicRawJob* job, HRESULT status, IBlackmagicRawProcessedImage* image) override {
        SdkPtr<IBlackmagicRawJob> decode(job);
        uint32_t width = 0;
        uint32_t height = 0;
        uint32_t capacity = 0;
        void* resource = nullptr;
        BlackmagicRawResourceFormat format{};
        BlackmagicRawResourceType type{};
        if (status != S_OK || !image || image->GetWidth(&width) != S_OK ||
            image->GetHeight(&height) != S_OK || width == 0 || height == 0 ||
            image->GetResourceType(&type) != S_OK || type != blackmagicRawResourceTypeBufferCPU ||
            image->GetResourceFormat(&format) != S_OK || format != blackmagicRawResourceFormatRGBU16 ||
            image->GetResource(&resource) != S_OK || !resource ||
            image->GetResourceSizeBytes(&capacity) != S_OK ||
            uint64_t{width} * height > capacity / 6) {
            return;
        }
        if (written != 0 && (width != previous_width || height != previous_height)) {
            return;
        }
        const size_t samples = size_t{width} * height * 3;
        const auto* rgb = static_cast<const uint16_t*>(resource);
        try {
            ppm.resize(samples * 2);
        } catch (const std::bad_alloc&) {
            return;
        }
        for (size_t sample = 0; sample < samples; ++sample) {
            ppm[2 * sample] = static_cast<unsigned char>(rgb[sample] >> 8);
            ppm[2 * sample + 1] = static_cast<unsigned char>(rgb[sample]);
        }
        if (std::printf("P6\n%u %u\n65535\n", width, height) < 0 ||
            std::fwrite(ppm.data(), 1, ppm.size(), stdout) != ppm.size()) {
            return;
        }
        previous_width = width;
        previous_height = height;
        ++written;
    }

    void ReadAudioComplete(IBlackmagicRawJob*, HRESULT, IBlackmagicRawAudioBuffer*) override {}
    void DecodeComplete(IBlackmagicRawJob*, HRESULT) override {}
    void TrimProgress(IBlackmagicRawJob*, float) override {}
    void TrimComplete(IBlackmagicRawJob*, HRESULT) override {}
    void SidecarMetadataParseWarning(IBlackmagicRawClip*, const char*, uint32_t, const char*) override {}
    void SidecarMetadataParseError(IBlackmagicRawClip*, const char*, uint32_t, const char*) override {}
    void PreparePipelineComplete(void*, HRESULT) override {}

    std::atomic<uint64_t> written{0};

private:
    std::atomic<ULONG> references{1};
    uint32_t previous_width = 0;
    uint32_t previous_height = 0;
    std::vector<unsigned char> ppm;
};

int fail(const char* message) {
    std::fprintf(stderr, "%s\n", message);
    return 1;
}

} // namespace

int main(int argc, char** argv) {
    if (argc != 3) {
        return fail("Usage: shrimply-braw INPUT.braw RUNTIME_DIRECTORY");
    }
    SdkPtr<IBlackmagicRawFactory> factory(CreateBlackmagicRawFactoryInstanceFromPath(argv[2]));
    if (!factory) {
        return fail("Could not load the Blackmagic RAW runtime");
    }
    IBlackmagicRaw* instance = nullptr;
    if (factory->CreateCodec(&instance) != S_OK || !instance) {
        return fail("Could not create the Blackmagic RAW decoder");
    }
    SdkPtr<IBlackmagicRaw> created(instance);
    void* decoder = nullptr;
    if (created->QueryInterface(IID_IBlackmagicRaw, &decoder) != S_OK || !decoder) {
        return fail("Blackmagic RAW runtime does not match the decoder's SDK version");
    }
    SdkPtr<FrameWriter> writer(new FrameWriter);
    SdkPtr<IBlackmagicRaw> codec(static_cast<IBlackmagicRaw*>(decoder));
    IBlackmagicRawClip* source = nullptr;
    if (codec->OpenClip(argv[1], &source) != S_OK || !source) {
        return fail("Could not open the BRAW clip");
    }
    SdkPtr<IBlackmagicRawClip> clip(source);
    uint64_t frames = 0;
    if (clip->GetFrameCount(&frames) != S_OK || frames == 0 ||
        codec->SetCallback(writer.get()) != S_OK) {
        return fail("Could not initialize BRAW frame decoding");
    }
    for (uint64_t index = 0; index < frames; ++index) {
        IBlackmagicRawJob* job = nullptr;
        if (clip->CreateJobReadFrame(index, &job) != S_OK || !job) {
            return fail("Could not start a BRAW read job");
        }
        if (job->Submit() != S_OK) {
            job->Release();
            return fail("Could not submit a BRAW read job");
        }
        if (codec->FlushJobs() != S_OK || writer->written != index + 1) {
            std::fprintf(stderr, "Could not decode BRAW frame %llu\n", static_cast<unsigned long long>(index));
            return 1;
        }
    }
    return std::fflush(stdout) == 0 ? 0 : fail("Could not finish writing the decoded BRAW frames");
}
