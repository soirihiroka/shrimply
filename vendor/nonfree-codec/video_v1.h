/* SPDX-License-Identifier: MIT */
#ifndef SHRIMPLY_VIDEO_V1_H
#define SHRIMPLY_VIDEO_V1_H

#include <stddef.h>
#include <stdint.h>

#ifdef _WIN32
#define SHRIMPLY_VIDEO_EXPORT __declspec(dllexport)
#else
#define SHRIMPLY_VIDEO_EXPORT __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* The v1 symbol names are the ABI version. A handle represents one video track. */
struct shrimply_video_info_v1 {
    uint32_t width, height;
    uint32_t rate_num, rate_den;
    uint64_t frames;
};

/* All calls on a handle are serialized by the caller. Handles can move between threads.
   Open and read return zero on success. The UTF-8 path is null terminated.
   Read fills a 64-byte-aligned loan with packed native-endian RGB16 for the
   absolute frame ordinal. It releases all access to the output before returning. */
SHRIMPLY_VIDEO_EXPORT int shrimply_video_open_v1(const char *path, void **clip, struct shrimply_video_info_v1 *info);
SHRIMPLY_VIDEO_EXPORT int shrimply_video_read_v1(void *clip, uint64_t index, uint8_t *output, size_t capacity);
SHRIMPLY_VIDEO_EXPORT void shrimply_video_close_v1(void *clip);

/* Optional CUDA provider. The importer writes RGBA16 to the caller-owned
   device allocation and closes the import before returning. */
#ifdef SHRIMPLY_RED_CUDA
SHRIMPLY_VIDEO_EXPORT int shrimply_video_read_cuda_v1(void *clip, uint64_t index, const uint8_t handle[64], uint32_t pitch);
#endif

#ifdef __cplusplus
}
#endif
#endif
