// SPDX-License-Identifier: MIT

#pragma once

#include <R3DSDKCuda.h>

#include <condition_variable>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <mutex>

namespace {

int select_cuda_device(const char* uuid) {
    int count = 0;
    if (!uuid || std::strlen(uuid) != sizeof(cudaUUID_t::bytes) * 2 ||
        cudaGetDeviceCount(&count) != cudaSuccess) return -1;
    constexpr char hex[] = "0123456789abcdef";
    for (int index = 0; index < count; ++index) {
        cudaDeviceProp device{};
        if (cudaGetDeviceProperties(&device, index) != cudaSuccess) continue;
        char candidate[sizeof(device.uuid.bytes) * 2];
        for (size_t i = 0; i < sizeof(device.uuid.bytes); ++i) {
            auto byte = static_cast<unsigned char>(device.uuid.bytes[i]);
            candidate[2 * i] = hex[byte >> 4];
            candidate[2 * i + 1] = hex[byte & 15];
        }
        if (std::memcmp(uuid, candidate, sizeof(candidate)) == 0 &&
            cudaSetDevice(index) == cudaSuccess) return index;
    }
    return -1;
}

__global__ void pack_rgba16(const uint16_t* rgb, uint8_t* rgba, uint32_t width, uint32_t height, uint32_t pitch) {
    const uint32_t x = blockIdx.x * blockDim.x + threadIdx.x;
    const uint32_t y = blockIdx.y * blockDim.y + threadIdx.y;
    if (x >= width || y >= height) return;
    const uint16_t* input = rgb + (size_t{y} * width + x) * 3;
    auto* output = reinterpret_cast<ushort4*>(rgba + size_t{y} * pitch);
    output[x] = make_ushort4(input[0], input[1], input[2], UINT16_MAX);
}

R3DSDK::EXT_CUDA_API cuda_allocators() {
    R3DSDK::EXT_CUDA_API api;
    api.cudaFree = cudaFree;
    api.cudaFreeArray = cudaFreeArray;
    api.cudaFreeHost = cudaFreeHost;
    api.cudaFreeMipmappedArray = cudaFreeMipmappedArray;
    api.cudaHostAlloc = cudaHostAlloc;
    api.cudaMalloc = cudaMalloc;
    api.cudaMalloc3D = cudaMalloc3D;
    api.cudaMalloc3DArray = cudaMalloc3DArray;
    api.cudaMallocArray = cudaMallocArray;
    api.cudaMallocHost = cudaMallocHost;
    api.cudaMallocMipmappedArray = cudaMallocMipmappedArray;
    api.cudaMallocPitch = cudaMallocPitch;
    return api;
}

class RedCuda {
public:
    explicit RedCuda(int device) : device(device), api(cuda_allocators()), cuda(api) {}

    ~RedCuda() {
        if (decoder_open) decoder.Close();
        if (stream) cudaStreamDestroy(stream);
        if (rgb) cudaFree(rgb);
        if (raw) cudaFree(raw);
    }

    bool open(R3DSDK::Clip& clip, R3DSDK::VideoDecodeMode mode, size_t packed_size) {
        if (R3DSDK::GpuDecoder::DecodeSupportedForClip(clip) != R3DSDK::DSDecodeOK ||
            cudaStreamCreateWithFlags(&stream, cudaStreamNonBlocking) != cudaSuccess) return false;
        cudaError_t status = cudaSuccess;
        if (cuda.checkCompatibility(device, stream, status) != R3DSDK::REDCuda::Status_Ok) return false;
        decoder.Open();
        decoder_open = true;
        R3DSDK::AsyncDecompressJob input;
        input.Clip = &clip;
        input.Mode = mode;
        raw_size = R3DSDK::GpuDecoder::GetSizeBufferNeeded(input);
        if (raw_size == 0 || raw_size > SIZE_MAX - 63) return false;
        host.reset(std::aligned_alloc(64, (raw_size + 63) & ~size_t{63}));
        return host && cudaMalloc(&raw, raw_size) == cudaSuccess &&
               cudaMalloc(&rgb, packed_size) == cudaSuccess;
    }

    int read(R3DSDK::Clip& clip, R3DSDK::ImageProcessingSettings& settings, const shrimply_video_info_v1& info,
             R3DSDK::VideoDecodeMode mode, uint64_t index, const uint8_t* handle, uint32_t pitch) {
        if (!handle || index >= info.frames || uint64_t{info.width} * sizeof(ushort4) > pitch ||
            pitch % sizeof(ushort4) != 0) return -1;

        R3DSDK::AsyncDecompressJob input;
        input.Clip = &clip;
        input.Mode = mode;
        input.VideoFrameNo = index;
        input.VideoTrackNo = 0;
        input.OutputBufferSize = raw_size;
        input.OutputBuffer = host.get();
        Completion completion;
        input.PrivateData = &completion;
        input.Callback = [](R3DSDK::AsyncDecompressJob* job, R3DSDK::DecodeStatus status) {
            auto& done = *static_cast<Completion*>(job->PrivateData);
            std::lock_guard lock(done.mutex);
            done.status = status;
            done.ready = true;
            done.signal.notify_one();
        };
        if (decoder.DecodeForGpuSdk(input) != R3DSDK::DSDecodeOK) return -2;
        {
            std::unique_lock lock(completion.mutex);
            completion.signal.wait(lock, [&] { return completion.ready; });
            if (completion.status != R3DSDK::DSDecodeOK) return -2;
        }

        auto* job = cuda.createDebayerJob();
        if (!job) return -3;
        job->mode = input.Mode;
        job->imageProcessingSettings = &settings;
        job->pixelType = R3DSDK::PixelType_16Bit_RGB_Interleaved;
        job->raw_host_mem = input.OutputBuffer;
        job->raw_device_mem = raw;
        job->output_device_mem = rgb;
        job->output_device_mem_size = size_t{info.width} * info.height * 6;
        if (R3DSDK::DebayerCudaJob::ResultFrameSize(job) != job->output_device_mem_size) {
            cuda.releaseDebayerJob(job);
            return -3;
        }
        cudaError_t error = cudaSuccess;
        const auto status = cuda.process(device, stream, job, error);
        cuda.releaseDebayerJob(job);
        if (status != R3DSDK::REDCuda::Status_Ok || error != cudaSuccess) {
            std::fprintf(stderr, "RED CUDA processing failed: SDK status %d, CUDA %s\n", status, cudaGetErrorString(error));
            return -3;
        }

        cudaIpcMemHandle_t memory;
        static_assert(sizeof(memory) == 64);
        std::memcpy(&memory, handle, sizeof(memory));
        void* device_output = nullptr;
        if (cudaIpcOpenMemHandle(&device_output, memory, cudaIpcMemLazyEnablePeerAccess) != cudaSuccess) return -4;
        const dim3 block(32, 8);
        const dim3 grid((info.width + block.x - 1) / block.x, (info.height + block.y - 1) / block.y);
        pack_rgba16<<<grid, block, 0, stream>>>(static_cast<const uint16_t*>(rgb),
                                               static_cast<uint8_t*>(device_output), info.width, info.height, pitch);
        const auto launch = cudaGetLastError();
        const auto completion_status = cudaStreamSynchronize(stream);
        const auto close = cudaIpcCloseMemHandle(device_output);
        return launch == cudaSuccess && completion_status == cudaSuccess && close == cudaSuccess ? 0 : -5;
    }

private:
    struct Completion {
        std::mutex mutex;
        std::condition_variable signal;
        R3DSDK::DecodeStatus status = R3DSDK::DSDecodeFailed;
        bool ready = false;
    };

    int device;
    R3DSDK::EXT_CUDA_API api;
    R3DSDK::REDCuda cuda;
    R3DSDK::GpuDecoder decoder;
    cudaStream_t stream = nullptr;
    std::unique_ptr<void, decltype(&std::free)> host{nullptr, std::free};
    void* raw = nullptr;
    void* rgb = nullptr;
    size_t raw_size = 0;
    bool decoder_open = false;
};

} // namespace
