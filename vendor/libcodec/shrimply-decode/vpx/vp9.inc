    if (avctx->opaque) {
        if (!s->ss_h || !s->ss_v || s->bytesperpixel != 1) abort();
        // 64 luma + 16 chroma cells (both chroma planes share flags).
        uint32_t *dst = filter_records(avctx, (row >> 3) * s->sb_cols + (col >> 3), 160);
        for (int ss = 0; ss <= 1; ss++) {
            for (int d = 0; d < 2; d++) {
                for (int y = 0; y < 8; y += 1 << ss) {
                    const uint8_t *mask = lflvl->mask[ss][d][y];
                    for (int x = 0; x < 8; x += 1 << ss) {
                        int bit = 1 << x;
                        int width = (mask[0] & bit) ? 16 : (mask[1] & bit) ? 8 : (mask[2] & bit) ? 4 : 0;
                        if (!(d ? row+y : col+x)) width = 0;
                        int inner = !ss ? !!(mask[3] & bit) : d ? !!(lflvl->mask[ss][1][y+1][2] & bit) : !!(mask[2] & (bit << 1));
                        if (!width && !inner) { dst++; continue; }
                        int level = lflvl->level[y*8+x];
                        if (level >= 64) abort();
                        *dst++ = s->filter_lut.mblim_lut[level] | (s->filter_lut.lim_lut[level] << 8) |
                                 ((level >> 4) << 16) | (width << 24) | (inner << 29);
                    }
                }
            }
        }
        return;
    }
