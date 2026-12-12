// Reuse FFmpeg's small autoregressive grain and scaling tables. Only the
// GPU touches the full resolution picture when applying the grain.
#include "libavcodec/aom_film_grain.c"

typedef struct {
    uint32_t flags, shift;
    int32_t uv[2][3];
    uint8_t scale[3][256];
    int8_t lut[3][GRAIN_HEIGHT+1][GRAIN_WIDTH];
    uint32_t offsets[];
} Grain;

_Static_assert(sizeof(Grain) == 4751*4, "grain.wgsl layout");

int grain_words(int w, int h) {
    return sizeof(Grain)/4 + ((w+31)/32)*((h+31)/32);
}

void grain_prepare(const AVFrame *frame, uint32_t *dst) {
    const AVFrameSideData *side = av_frame_get_side_data(frame, AV_FRAME_DATA_FILM_GRAIN_PARAMS);
    if (!side) return;
    const AVFilmGrainParams *p = (const AVFilmGrainParams *)side->data;
    if (p->type != AV_FILM_GRAIN_PARAMS_AV1) abort();
    const AVFilmGrainAOMParams *a = &p->codec.aom;
    Grain *g = (Grain *)dst;
    g->shift = a->scaling_shift;
    g->flags = (a->chroma_scaling_from_luma << 3) | (a->overlap_flag << 4) |
               (a->limit_output_range << 5);
    generate_grain_y_c_8(g->lut[0], p);
    if (a->num_y_points) {
        g->flags |= 1;
        generate_scaling_8(a->y_points, a->num_y_points, g->scale[0]);
    }
    for (int c = 0; c < 2; c++) {
        if (!a->num_uv_points[c] && !a->chroma_scaling_from_luma) continue;
        g->flags |= 2 << c;
        generate_grain_uv_c_8(g->lut[c+1], g->lut[0], p, c, 1, 1);
        if (a->num_uv_points[c])
            generate_scaling_8(a->uv_points[c], a->num_uv_points[c], g->scale[c+1]);
        g->uv[c][0] = a->uv_mult_luma[c];
        g->uv[c][1] = a->uv_mult[c];
        g->uv[c][2] = a->uv_offset[c];
    }
    uint32_t *offset = g->offsets;
    for (int y = 0; y*32 < frame->height; y++) {
        unsigned seed = p->seed ^ (((y*37+178)&255)<<8) ^ ((y*173+105)&255);
        for (int x = 0; x < frame->width; x+=32)
            *offset++ = get_random_number(8, &seed);
    }
}
