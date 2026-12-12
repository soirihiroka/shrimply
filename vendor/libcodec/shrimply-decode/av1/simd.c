// 8-bit dav1d DSP overrides for WebAssembly. Keep its dispatch table,
// padding rules, scaled predictions and narrow-block fallbacks.
#include <wasm_simd128.h>
#define dav1d_mc_dsp_init_8bpc stock_mc
#define dav1d_cdef_dsp_init_8bpc stock_cdef
#include "src/mc_tmpl.c"
#include "src/cdef_tmpl.c"
#undef dav1d_mc_dsp_init_8bpc
#undef dav1d_cdef_dsp_init_8bpc

// dav1d initializes each context's DSP table synchronously at first
// picture submission. Workers use only that table, never this selector.
_Thread_local int av1_simd;

static inline v128_t taps(const pixel *src, ptrdiff_t step, const int8_t *f, int rnd) {
    v128_t sum = wasm_i16x8_splat(rnd);
    // Even the sharp filter's positive weights sum to at most 92.
    #pragma clang loop unroll(full)
    for (int k = 0; k < 8; k++) {
        v128_t v = wasm_u16x8_load8x8(src + (k - 3)*step);
        sum = wasm_i16x8_add(sum, wasm_i16x8_mul(v, wasm_i16x8_splat(f[k])));
    }
    return sum;
}

static inline v128_t vertical(const v128_t *mid, const int8_t *f, int shift) {
    v128_t lo = wasm_i32x4_splat(1 << (shift-1)), hi = lo;
    #pragma clang loop unroll(full)
    for (int k = 0; k < 8; k++) {
        v128_t coeff = wasm_i16x8_splat(f[k]);
        lo = wasm_i32x4_add(lo, wasm_i32x4_extmul_low_i16x8(mid[k], coeff));
        hi = wasm_i32x4_add(hi, wasm_i32x4_extmul_high_i16x8(mid[k], coeff));
    }
    return wasm_i16x8_narrow_i32x4(wasm_i32x4_shr(lo, shift), wasm_i32x4_shr(hi, shift));
}

// A compound predictor keeps four fractional bits. Final predictions
// round directly to pixels. Work on eight columns at a time so temporary
// storage is bounded by 135 vectors even for a 128x128 prediction.
static NOINLINE void predict(pixel *dst, ptrdiff_t stride, int16_t *tmp,
                             const pixel *src, ptrdiff_t src_stride,
                             int w, int h, int mx, int my, int type) {
    const int filter_type = dav1d_filter_dir[type][1] | (dav1d_filter_dir[type][0] << 2);
    if ((w & 7) || !(mx | my)) {
        if (tmp) prep_8tap_c(tmp, src, src_stride, w, h, mx, my, filter_type);
        else put_8tap_c(dst, stride, src, src_stride, w, h, mx, my, filter_type);
        return;
    }
    GET_FILTERS();
    for (int x = 0; x < w; x += 8) {
        v128_t mid[128+7];
        if (fh && fv) {
            for (int y = 0; y < h+7; y++)
                mid[y] = wasm_i16x8_shr(taps(src+x+(y-3)*src_stride, 1, fh, 2), 2);
        }
        for (int y = 0; y < h; y++) {
            v128_t row;
            if (fh && fv) row = vertical(mid+y, fv, tmp ? 6 : 10);
            else {
                int rnd = tmp ? 2 : fh ? 34 : 32;
                row = wasm_i16x8_shr(taps(src+x+y*src_stride, fh ? 1 : src_stride,
                                          fh ? fh : fv, rnd), tmp ? 2 : 6);
            }
            if (tmp) wasm_v128_store(tmp+x+y*w, row);
            else wasm_v128_store64_lane(dst+x+y*stride, wasm_u8x16_narrow_i16x8(row, row), 0);
        }
    }
}

#define init_mc_fn(type, name, opt) \
    static decl_mc_fn(put_##name) { predict(dst, dst_stride, NULL, src, src_stride, w,h,mx,my,type); }
#define init_mct_fn(type, name, opt) \
    static decl_mct_fn(prep_##name) { predict(NULL, 0, tmp, src, src_stride, w,h,mx,my,type); }
init_8tap_fns(simd);
#undef init_mc_fn
#undef init_mct_fn

void dav1d_mc_dsp_init_8bpc(Dav1dMCDSPContext *c) {
    stock_mc(c);
    if (!av1_simd) return;
    #define init_mc_fn(type, name, opt) c->mc[type] = put_##name
    #define init_mct_fn(type, name, opt) c->mct[type] = prep_##name
    init_8tap_fns(simd);
}

// Apply the CDEF threshold to eight signed differences together. The
// INT16_MIN sentinel from padding contributes zero and cannot widen bounds.
static inline v128_t constrained(v128_t diff, int strength, int shift) {
    v128_t a = wasm_i16x8_abs(diff);
    v128_t limit = wasm_u16x8_sub_sat(wasm_i16x8_splat(strength), wasm_u16x8_shr(a, shift));
    v128_t v = wasm_u16x8_min(a, limit);
    return wasm_v128_bitselect(wasm_i16x8_neg(v), v, wasm_i16x8_shr(diff, 15));
}

static decl_cdef_fn(filter_luma) {
    int16_t buf[12*12], *p = buf + 26;
    padding(p, 12, dst, stride, left, top, bottom, 8, 8, edges);
    const int ps = pri_strength ? imax(0, damping - ulog2(pri_strength)) : 0;
    const int ss = sec_strength ? damping - ulog2(sec_strength) : 0;
    const int weight = 4 - (pri_strength & 1);
    for (int y = 0; y < 8; y++, p += 12, dst += stride) {
        v128_t px = wasm_v128_load(p), lo = px, hi = px, sum = wasm_i16x8_splat(0);
        #pragma clang loop unroll(full)
        for (int k = 0; k < 2; k++) {
            #pragma clang loop unroll(full)
            for (int i = 0; i < 3; i++) {
                int off = dav1d_cdef_directions[dir + 2*i][k];
                int primary = i == 1;
                int s = primary ? pri_strength : sec_strength;
                if (!s) continue;
                int tap = primary ? (k ? 6-weight : weight) : 2-k;
                v128_t pair = wasm_i16x8_splat(0);
                #pragma clang loop unroll(full)
                for (int sign = -1; sign <= 1; sign += 2) {
                    v128_t v = wasm_v128_load(p + sign*off);
                    lo = wasm_u16x8_min(lo, v);
                    hi = wasm_i16x8_max(hi, v);
                    pair = wasm_i16x8_add(pair, constrained(wasm_i16x8_sub(v, px), s, primary ? ps : ss));
                }
                sum = wasm_i16x8_add(sum, wasm_i16x8_mul(pair, wasm_i16x8_splat(tap)));
            }
        }
        sum = wasm_i16x8_add(sum, wasm_i16x8_add(wasm_i16x8_shr(sum, 15), wasm_i16x8_splat(8)));
        v128_t out = wasm_i16x8_add(px, wasm_i16x8_shr(sum, 4));
        if (pri_strength && sec_strength) out = wasm_i16x8_max(lo, wasm_i16x8_min(hi, out));
        wasm_v128_store64_lane(dst, wasm_u8x16_narrow_i16x8(out, out), 0);
    }
}

void dav1d_cdef_dsp_init_8bpc(Dav1dCdefDSPContext *c) {
    stock_cdef(c);
    if (av1_simd) c->fb[0] = filter_luma;
}
