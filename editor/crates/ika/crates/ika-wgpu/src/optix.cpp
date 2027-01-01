// CUDA and OptiX are loaded only when a scene explicitly requests denoising.
#include <cuda.h>
#include <optix.h>
#include <optix_function_table_definition.h>
#include <optix_stubs.h>

#include <cstdint>
#include <cstring>
#include <dlfcn.h>
#include <memory>
#include <unistd.h>

namespace {
template <typename T> T symbol(void *library, const char *name) {
    if (!library) throw "libcuda.so.1 unavailable";
    auto fn = reinterpret_cast<T>(dlsym(library, name));
    if (!fn) throw name;
    return fn;
}

// Expand CUDA's versioned ABI aliases before stringifying their symbol names.
#define SYMBOL(name) #name
#define CUDA_FN(name) decltype(&::name) name = symbol<decltype(&::name)>(library, SYMBOL(name))
struct Driver {
    void *library = dlopen("libcuda.so.1", RTLD_NOW | RTLD_LOCAL);
    CUDA_FN(cuInit);
    CUDA_FN(cuDeviceGetCount);
    CUDA_FN(cuDeviceGet);
    CUDA_FN(cuDeviceGetUuid);
    CUDA_FN(cuGetErrorName);
    CUDA_FN(cuDevicePrimaryCtxRetain);
    CUDA_FN(cuDevicePrimaryCtxRelease);
    CUDA_FN(cuCtxPushCurrent);
    CUDA_FN(cuCtxPopCurrent);
    CUDA_FN(cuStreamCreate);
    CUDA_FN(cuStreamSynchronize);
    CUDA_FN(cuStreamDestroy);
    CUDA_FN(cuMemAlloc);
    CUDA_FN(cuMemFree);
    CUDA_FN(cuImportExternalMemory);
    CUDA_FN(cuExternalMemoryGetMappedBuffer);
    CUDA_FN(cuDestroyExternalMemory);
};
#undef CUDA_FN
#undef SYMBOL

const Driver &cuda() {
    static const Driver api;
    return api;
}

void check(CUresult result) {
    if (result == CUDA_SUCCESS) return;
    const char *error = nullptr;
    cuda().cuGetErrorName(result, &error);
    throw(error ? error : "CUDA driver failure");
}

void check(OptixResult result) {
    if (result != OPTIX_SUCCESS) throw optixGetErrorName(result);
}

struct Current {
    explicit Current(CUcontext context) { check(cuda().cuCtxPushCurrent(context)); }
    ~Current() {
        CUcontext previous;
        cuda().cuCtxPopCurrent(&previous);
    }
};

struct Descriptor {
    int fd;
    ~Descriptor() {
        if (fd >= 0) close(fd);
    }
};

struct Mapping {
    CUexternalMemory memory = nullptr;
    CUdeviceptr pixels = 0;

    void acquire(int &fd, uint64_t allocation, uint64_t bytes) {
        CUDA_EXTERNAL_MEMORY_HANDLE_DESC external{};
        external.type = CU_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD;
        external.handle.fd = fd;
        external.size = allocation;
        external.flags = CUDA_EXTERNAL_MEMORY_DEDICATED;
        check(cuda().cuImportExternalMemory(&memory, &external));
        fd = -1; // CUDA takes ownership only on a successful import.
        CUDA_EXTERNAL_MEMORY_BUFFER_DESC buffer{};
        buffer.size = bytes;
        check(cuda().cuExternalMemoryGetMappedBuffer(&pixels, memory, &buffer));
    }
    ~Mapping() {
        if (pixels) cuda().cuMemFree(pixels);
        if (memory) cuda().cuDestroyExternalMemory(memory);
    }
};

// Matches the checked, repr(C) plane layout in optix.rs.
struct Layout {
    uint32_t width, height, input_pitch, output_pitch;
    uint64_t offset, size;
};

struct Session {
    CUdevice device{};
    CUuuid uuid{};
    CUcontext context = nullptr;
    CUstream stream = nullptr;
    OptixDeviceContext optix = nullptr;
    OptixDenoiser denoiser = nullptr;
    OptixDenoiserSizes sizes{};
    CUdeviceptr state = 0, scratch = 0;
    unsigned width = 0, height = 0, scale = 0;

    explicit Session(const uint8_t *target) {
        static const auto initialized = cuda().cuInit(0);
        check(initialized);
        static const auto loaded = optixInit();
        check(loaded);
        int count;
        check(cuda().cuDeviceGetCount(&count));
        for (int i = 0; i < count; ++i) {
            check(cuda().cuDeviceGet(&device, i));
            check(cuda().cuDeviceGetUuid(&uuid, device));
            if (matches(target)) {
                check(cuda().cuDevicePrimaryCtxRetain(&context, device));
                return;
            }
        }
        throw "no CUDA device matches the Vulkan UUID";
    }

    bool matches(const uint8_t *target) const {
        static_assert(sizeof(uuid.bytes) == 16);
        return std::memcmp(uuid.bytes, target, sizeof(uuid.bytes)) == 0;
    }

    void setup(unsigned w, unsigned h, unsigned factor) {
        scale = factor;
        width = w;
        height = h;
        check(cuda().cuStreamCreate(&stream, CU_STREAM_NON_BLOCKING));
        check(optixDeviceContextCreate(context, nullptr, &optix));
        const auto model = scale == 2 ? OPTIX_DENOISER_MODEL_KIND_UPSCALE2X : OPTIX_DENOISER_MODEL_KIND_AOV;
        OptixDenoiserOptions options{1, 1, OPTIX_DENOISER_ALPHA_MODE_COPY};
        check(optixDenoiserCreate(optix, model, &options, &denoiser));
        // Query the output extent, then set up the maximum input extent.
        check(optixDenoiserComputeMemoryResources(denoiser, w * scale, h * scale, &sizes));
        check(cuda().cuMemAlloc(&state, sizes.stateSizeInBytes));
        check(cuda().cuMemAlloc(&scratch, sizes.withoutOverlapScratchSizeInBytes));
        check(optixDenoiserSetup(denoiser, stream, w, h, state, sizes.stateSizeInBytes, scratch,
                                 sizes.withoutOverlapScratchSizeInBytes));
    }

    ~Session() {
        if (cuda().cuCtxPushCurrent(context) == CUDA_SUCCESS) {
            if (stream) cuda().cuStreamSynchronize(stream);
            if (denoiser) optixDenoiserDestroy(denoiser);
            if (state) cuda().cuMemFree(state);
            if (scratch) cuda().cuMemFree(scratch);
            if (optix) optixDeviceContextDestroy(optix);
            if (stream) cuda().cuStreamDestroy(stream);
            CUcontext previous;
            cuda().cuCtxPopCurrent(&previous);
        }
        cuda().cuDevicePrimaryCtxRelease(device);
    }
};
} // namespace

extern "C" const char *ika_optix_denoise(const Layout *layout, int fd,
                                         uint64_t allocation, const uint8_t *uuid, float blend) noexcept {
    thread_local std::unique_ptr<Session> cache;
    Descriptor descriptor{fd};
    try {
        const unsigned width = layout->width, height = layout->height;
        const unsigned scale = layout->offset ? 2 : 1;
        if (cache && (!cache->matches(uuid) || cache->width != width || cache->height != height ||
                      cache->scale != scale))
            cache.reset();
        if (!cache) cache = std::make_unique<Session>(uuid);
        auto &session = *cache;
        Current current(session.context);
        if (!session.denoiser) session.setup(width, height, scale);
        const uint64_t plane = uint64_t(layout->input_pitch) * height;
        Mapping mapping;
        mapping.acquire(descriptor.fd, allocation, layout->size);
        auto image = [&](unsigned i) {
            return OptixImage2D{mapping.pixels + i * plane, width, height,
                                layout->input_pitch,        8,     OPTIX_PIXEL_FORMAT_HALF4};
        };
        OptixDenoiserGuideLayer guides{};
        guides.normal = image(1);
        guides.albedo = image(2);
        OptixDenoiserLayer layer{};
        layer.type = OPTIX_DENOISER_AOV_TYPE_BEAUTY;
        layer.input = image(0);
        layer.output = {
            mapping.pixels + layout->offset, width * scale, height * scale, layout->output_pitch, 8,
            OPTIX_PIXEL_FORMAT_HALF4};
        // No tiling: a null hdrAverageColor computes autoexposure over the whole frame.
        OptixDenoiserParams params{};
        params.blendFactor = blend;
        const auto result = optixDenoiserInvoke(
            session.denoiser, session.stream, &params, session.state, session.sizes.stateSizeInBytes,
            &guides, &layer, 1, 0, 0, session.scratch, session.sizes.withoutOverlapScratchSizeInBytes);
        check(cuda().cuStreamSynchronize(session.stream));
        check(result);
        return nullptr;
    } catch (const char *error) {
        cache.reset();
        return error;
    } catch (...) {
        cache.reset();
        return "unexpected native OptiX failure";
    }
}
