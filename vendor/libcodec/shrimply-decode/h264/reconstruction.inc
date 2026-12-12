// FFmpeg stores four adjacent 4x4 counts in each eight-byte row.
// Inter luma has no separate DC transform, so a zero count is conclusive.
static inline unsigned luma_mask(const uint8_t *counts)
{
    const uint8_t *p = counts + scan8[0];
#if defined(__wasm_simd128__)
    v128_t a = wasm_v128_load(p), b = wasm_v128_load(p+16);
    v128_t v = wasm_i8x16_shuffle(a,b, 0,1,8,9,2,3,10,11, 16,17,24,25,18,19,26,27);
    return wasm_i8x16_bitmask(wasm_i8x16_ne(v, wasm_i8x16_splat(0)));
#elif defined(__SSE2__)
    __m128i a = _mm_loadu_si128((const __m128i *)p);
    __m128i b = _mm_loadu_si128((const __m128i *)(p+16));
    __m128i v = _mm_unpacklo_epi16(_mm_unpacklo_epi32(a,b), _mm_unpackhi_epi32(a,b));
    return 0xffff ^ _mm_movemask_epi8(_mm_cmpeq_epi8(v, _mm_setzero_si128()));
#else
    unsigned mask = 0;
    for (int i = 0; i < 16; ++i)
        mask |= (counts[scan8[i]] != 0) << i;
    return mask;
#endif
}

static inline void emit_block(uint32_t *words, Part *part, int16_t *block)
{
    memcpy(words + part->end, block, 32);
    part->end += 8;
    memset(block, 0, 32);
}

void ff_h264_hl_decode_mb(const H264Context *h, H264SliceContext *sl)
{
    Front *f = h->avctx->opaque;
    if (!f) {
        cpu_mb(h, sl);
        return;
    }
    const int index = sl->mb_y * h->mb_width + sl->mb_x;
    if (sl->slice_num < 1 || sl->slice_num > MAX_PARTS) abort();
    Part *part = &f->parts[sl->slice_num - 1];
    if (index == sl->first_mb_addr) {
        part->worker = pthread_self();
        part->first = index;
        part->end = payload_start(f->total, index);
    }
    if (index != part->first + part->seen++ || index >= f->total)
        abort();
    if (!f->mode) {
        cpu_mb(h, sl);
        return;
    }
    const int type = h->cur_pic.mb_type[sl->mb_xy];
    if (h->mb_width * 16 != f->width || h->mb_height * 16 != f->height ||
        h->pixel_shift || CHROMA(h) != 1 || !h->ps.sps->frame_mbs_only_flag ||
        sl->deblocking_filter || sl->pwt.use_weight || IS_8x8DCT(type) ||
        !h->ps.pps->constrained_intra_pred || h->ps.sps->ref_frame_count != 1 ||
        (sl->slice_type != AV_PICTURE_TYPE_I && sl->slice_type != AV_PICTURE_TYPE_P)) {
        fprintf(stderr, "Unsupported stream: use the constrained I/P benchmark encoder.\n");
        abort();
    }
    if (sl->slice_type == AV_PICTURE_TYPE_I) {
        cpu_mb(h, sl);
        // With no loop filter and row-aligned slices, each finished strip
        // can be packed while the other workers are still reconstructing.
        if (f->mode == 4) {
            if (sl->resync_mb_x) abort();
            if (sl->mb_x + 1 == h->mb_width)
                transfer(f, h->cur_pic.f, sl->mb_y * 16, 16, (uint8_t *)f->words, 0);
        }
        return;
    }
    // P-skip with a zero predicted motion vector is exactly the blitted reference.
    if (f->mode == 4 && IS_SKIP(type) && !AV_RN32(sl->mv_cache[0][scan8[0]]))
        return;
    // Each record describes one 16x16 macroblock. Payloads are packed after
    // the table, either raw intra pixels or nonempty 4x4 coefficient blocks.
    uint32_t *record = f->words + HEADER + (part->first + part->active) * RECORD;
    record[0] = index;
    record[1] = part->end;
    record[2] = 0;
    if (IS_INTRA(type)) {
        cpu_mb(h, sl);
        record[2] = 1u << 31;
        for (int c = 0; c < 3; ++c) {
            int size = c ? 8 : 16, stride = h->cur_pic.f->linesize[c];
            const uint8_t *src = h->cur_pic.f->data[c] + size * (sl->mb_y * stride + sl->mb_x);
            for (int y = 0; y < size; ++y) {
                memcpy(f->words + part->end, src + y * stride, size);
                part->end += size / 4;
            }
        }
    } else {
        h->list_counts[sl->mb_xy] = sl->list_count;
        int moved = 0;
        // No sub-8x8 partitions in the test encodes. Check the four
        // sub-vectors only for partition types that could contain them.
        for (int i = 0; i < 4; ++i) {
            const int n = scan8[4*i];
            uint32_t mv = AV_RN32(sl->mv_cache[0][n]);
            if (sl->ref_cache[0][n]) abort();
            if (IS_8X8(type)) {
                for (int j = 1; j < 4; ++j)
                    if (mv != AV_RN32(sl->mv_cache[0][scan8[4*i+j]])) abort();
            }
            record[3+i] = mv;
            moved |= mv != 0;
        }
        if (!IS_SKIP(type) && (sl->cbp & 0x3f)) {
            const uint8_t *nnz = sl->non_zero_count_cache;
            unsigned mask = 0;
            if (f->kernel && (sl->cbp & 15)) {
                mask = luma_mask(nnz);
                for (unsigned bits = mask; bits; bits &= bits-1)
                    emit_block(f->words, part, sl->mb + 16*__builtin_ctz(bits));
            }
            uint32_t dc[6];
            int used = 0;
            if (sl->cbp & 0x30) {
                for (int c = 0; c < 2; ++c) {
                    if (!nnz[scan8[CHROMA_DC_BLOCK_INDEX + c]]) continue;
                    int16_t *b = sl->mb + 256*(c+1);
                    int q = h->ps.pps->dequant4_coeff[4+c][sl->chroma_qp[c]][0];
                    if (f->kernel < 2) {
                        h->h264dsp.chroma_dc_dequant_idct(b, q);
                        continue;
                    }
                    // The shader expands one DC packet per plane. Keep the
                    // separately transmitted AC blocks free of DC values.
                    mask |= 1u << (24+c);
                    dc[used++] = (uint16_t)b[0] | (uint32_t)b[16] << 16;
                    dc[used++] = (uint16_t)b[32] | (uint32_t)b[48] << 16;
                    dc[used++] = q;
                    b[0] = b[16] = b[32] = b[48] = 0;
                }
            }
            // The scalar control visits all 24 blocks. In the vector path,
            // only chroma AC or CPU-transformed DC can still need emitting.
            const int chroma = sl->cbp & (f->kernel >= 2 ? 0x20 : 0x30);
            const int last = (!f->kernel || chroma) ? 24 : 16;
            for (int i = f->kernel ? 16 : 0; i < last; ++i) {
                int n = i < 20 ? i : i + 12;
                int16_t *block = sl->mb + n * 16;
                if (nnz[scan8[n]] || block[0]) {
                    mask |= 1u << i;
                    emit_block(f->words, part, block);
                }
            }
            if (used) {
                memcpy(f->words + part->end, dc, used*4);
                part->end += used;
            }
            record[2] = mask;
        }
        if (f->mode >= 3 && !moved && !record[2])
            return;
    }
    ++part->active;
}

// Only the one-reference, no-reordering, POC type 2 fixtures can resume
// with reference pixels exclusively on the GPU. Check the live reference
// after all slice workers have joined.
static H264Context *seek_context(Front *f)
{
    H264Context *h = f->codec->priv_data;
    const SPS *sps = h->ps.sps;
    if (!sps || sps->poc_type != 2 || sps->log2_max_frame_num != 4 ||
        sps->ref_frame_count != 1 || h->short_ref_count != 1 ||
        h->long_ref_count || f->codec->has_b_frames || !h->short_ref[0])
        abort();
    return h;
}

API void front_checkpoint(Front *f)
{
    H264Context *h = seek_context(f);
    if (h->poc.frame_num != 0 || h->short_ref[0]->frame_num != 0) abort();
}

// The Rust index selects a reference in the same GOP. Only frame_num is
// needed for P prediction and sliding-window marking. Keep output POC
// increasing across a backward jump so the codec never reorders our output.
API void front_resume(Front *f, unsigned frame_num)
{
    H264Context *h = seek_context(f);
    H264POCContext *p = &h->poc;
    if (frame_num >= 16 || p->prev_frame_num_offset > INT_MAX/2 - 32) abort();
    if ((int)frame_num < p->prev_frame_num)
        p->prev_frame_num_offset += 16;
    h->short_ref[0]->frame_num = p->prev_frame_num = frame_num;
}

static int collect(Front *f, int total)
{
    int seen = 0, active = 0, workers = 0;
    for (int i = 0; i < MAX_PARTS && f->parts[i].seen; ++i) {
        const Part *p = &f->parts[i];
        if (p->first != seen) abort();
        seen += p->seen;
        int j = 0;
        while (j < i && !pthread_equal(f->parts[j].worker, p->worker)) j++;
        workers += j == i;
        if (!p->active) continue;
        if (active != p->first)
            memmove(f->words + HEADER + RECORD * active,
                    f->words + HEADER + RECORD * p->first, RECORD*p->active*4);
        active += p->active;
    }
    if (seen != total) abort();
    f->workers = FFMAX(f->workers, workers);
    if (!f->mode) return 0;
    if (f->frame->pict_type == AV_PICTURE_TYPE_I) {
        if (f->mode != 4) front_pixels(f);
        return -f->width*f->height*3/2;
    }

    f->words[0] = f->width;
    f->words[1] = f->height;
    f->words[2] = active;
    f->words[3] = f->kernel == 3;
    return 1;
}

static int pack(uint32_t *words, const Part *parts, int mode)
{
    // Compact after joining. Once all the records are at the front, no
    // unread records can be clobbered by shifting a payload left.
    int total = words[0] * words[1] / 256;
    int end = HEADER + RECORD * (mode == 4 ? words[2] : total);
    // In scatter mode, preserve the workers' absolute offsets and upload
    // each populated range directly. Store byte ranges after the records.
    int scatter = words[3];
    uint32_t *spans = words + end;
    words[3] = 0;
    uint32_t *dst = words + HEADER;
    for (int i = 0; i < MAX_PARTS && parts[i].seen; ++i) {
        const Part *p = &parts[i];
        int start = payload_start(total, p->first);
        int count = p->end - start;
        if (scatter) {
            if (count) {
                *spans++ = start*4;
                *spans++ = count*4;
                words[3]++;
            }
        } else if (start != end) {
            memmove(words + end, words + start, count*4);
            for (int k = 0; k < p->active; ++k)
                dst[RECORD*k+1] -= start - end;
        }
        dst += RECORD * p->active;
        end += count;
    }
    // The span list is host-only.
    return end*4;
}

#ifndef __EMSCRIPTEN__
size_t front_trailer(void) { return sizeof(Part) * MAX_PARTS / sizeof(uint32_t); }

// The arena trailer holds a private snapshot for the uploader. Use memcpy
// since the Rust word buffer need not satisfy pthread_t alignment.
int front_pack(uint32_t *dst, size_t words)
{
    Part parts[MAX_PARTS];
    memcpy(parts, dst + words - front_trailer(), sizeof(parts));
    return pack(dst, parts, 4);
}

// Temporarily borrow a Rust-owned arena. All slice workers finish before
// front_decode_into returns, so the uploader can take ownership immediately.
int front_decode_into(Front *f, uint32_t offset, int length, int reset,
                      uint32_t *dst, size_t words)
{
    if (!f->codec->opaque || f->mode != 4 || words < front_trailer() + payload_start(f->total, f->total)) abort();
    uint32_t *saved = f->words;
    f->words = dst;
    int status = decode(f, offset, length, reset);
    if (status > 0)
        memcpy(dst + words - front_trailer(), f->parts, sizeof(f->parts));
    f->words = saved;
    return status;
}
#endif
