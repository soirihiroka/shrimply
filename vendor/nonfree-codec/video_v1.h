/* SPDX-License-Identifier: MIT */
#ifndef SHRIMPLY_VIDEO_V1_H
#define SHRIMPLY_VIDEO_V1_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The v1 symbol names are the ABI version. A handle represents one video track. */
struct shrimply_video_info_v1 {
    uint32_t width, height;
    uint32_t rate_num, rate_den;
    uint64_t frames;
};

/* Full-range packed RGB, three native-endian u16 samples per pixel.
   The buffer is immutable and valid until release is called exactly once.
   Release may run on a different thread. It must not access the caller. */
struct shrimply_video_frame_v1 {
    const uint8_t *data;
    size_t size;
    uint32_t stride;
    void *owner;
    void (*release)(void *owner);
};

/* All calls on a handle are serialized by the caller. Handles can move between threads.
   Open and read return zero on success. On failure no ownership is transferred.
   The UTF-8 path is null terminated. The decoder receives absolute frame ordinals. */
int shrimply_video_open_v1(const char *path, void **clip, struct shrimply_video_info_v1 *info);
int shrimply_video_read_v1(void *clip, uint64_t index, struct shrimply_video_frame_v1 *frame);
void shrimply_video_close_v1(void *clip);

#ifdef __cplusplus
}
#endif
#endif
