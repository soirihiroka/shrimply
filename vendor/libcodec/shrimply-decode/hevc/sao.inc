    if (s->avctx->opaque) {
        if (sps->log2_ctb_size != 5 || sps->bit_depth != 8 || sps->chroma_format_idc != 1 ||
            sps->pcm_enabled || pps->tiles_enabled_flag || sps->width != s->avctx->coded_width ||
            sps->height != s->avctx->coded_height) abort();
        uint32_t *dst = filter_records(s->avctx, ctb_addr_rs, 6);
        for (int c = 0; c < 3; c++) {
            int type = sao->type_idx[c];
            if (type == SAO_NOT_APPLIED) continue;
            dst[2*c] = type | ((type == SAO_BAND ? sao->band_position[c] : sao->eo_class[c]) << 8);
            for (int j = 0; j < 4; j++)
                dst[2*c+1] |= (uint32_t)(uint8_t)sao->offset_val[c][j+1] << (8*j);
        }
        return;
    }
