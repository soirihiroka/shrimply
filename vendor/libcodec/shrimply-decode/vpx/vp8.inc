        // In GPU mode FFmpeg skips both the filtering pass and its border
        // exchanges. Record thresholds while the macroblock is still hot.
        if (avctx->opaque && s->filter.level) {
            VP8FilterStrength strength;
            filter_level_for_mb(s, mb, &strength, is_vp7);
            int level = strength.filter_level;
            int hev = (level >= 15) + (!s->keyframe && level >= 20) + (level >= 40);
            if (level)
                *filter_records(avctx, mb_y * s->mb_width + mb_x, 1) =
                    (2*level + strength.inner_limit) | (strength.inner_limit << 8) | (hev << 16) |
                    (!!strength.inner_filter << 24) | (!!s->filter.simple << 25);
        }
