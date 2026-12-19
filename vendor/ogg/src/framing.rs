use core::ffi::{c_char, c_int, c_long};
use core::mem::size_of;
use core::ptr;

use crate::{
    OggIovec, OggPacket, OggPage, OggStreamState, OggSyncState, crc, free, malloc, realloc,
};

const OGG_CAPTURE: [u8; 4] = *b"OggS";
const HEADER_FIXED_LEN: usize = 27;
const DEFAULT_PAGE_FILL: c_int = 4096;

#[inline]
unsafe fn read_u32_le(p: *const u8) -> u32 {
    unsafe { u32::from_le_bytes([*p, *p.add(1), *p.add(2), *p.add(3)]) }
}

#[inline]
unsafe fn read_i64_le(p: *const u8) -> i64 {
    unsafe {
        i64::from_le_bytes([
            *p,
            *p.add(1),
            *p.add(2),
            *p.add(3),
            *p.add(4),
            *p.add(5),
            *p.add(6),
            *p.add(7),
        ])
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_page_version(og: *const OggPage) -> c_int {
    unsafe { *(*og).header.add(4) as c_int }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_page_continued(og: *const OggPage) -> c_int {
    unsafe { (*(*og).header.add(5) & 0x01) as c_int }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_page_bos(og: *const OggPage) -> c_int {
    unsafe { (*(*og).header.add(5) & 0x02) as c_int }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_page_eos(og: *const OggPage) -> c_int {
    unsafe { (*(*og).header.add(5) & 0x04) as c_int }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_page_granulepos(og: *const OggPage) -> i64 {
    unsafe { read_i64_le((*og).header.add(6)) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_page_serialno(og: *const OggPage) -> c_int {
    unsafe { read_u32_le((*og).header.add(14)) as c_int }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_page_pageno(og: *const OggPage) -> c_long {
    unsafe { read_u32_le((*og).header.add(18)) as c_long }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_page_packets(og: *const OggPage) -> c_int {
    let header = unsafe { (*og).header };
    let n = unsafe { *header.add(26) } as usize;
    let mut count = 0;
    let mut i = 0;
    while i < n {
        if unsafe { *header.add(HEADER_FIXED_LEN + i) } < 255 {
            count += 1;
        }
        i += 1;
    }
    count
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_page_checksum_set(og: *mut OggPage) {
    if og.is_null() {
        return;
    }
    let og = unsafe { &mut *og };
    unsafe {
        ptr::write_bytes(og.header.add(22), 0, 4);
    }
    let mut crc_reg = 0;
    if og.header_len > 0 {
        crc_reg = unsafe { crc::update(crc_reg, og.header, og.header_len as usize) };
    }
    if og.body_len > 0 {
        crc_reg = unsafe { crc::update(crc_reg, og.body, og.body_len as usize) };
    }
    let bytes = crc_reg.to_le_bytes();
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), og.header.add(22), 4);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_init(os: *mut OggStreamState, serialno: c_int) -> c_int {
    if os.is_null() {
        return -1;
    }
    unsafe {
        ptr::write_bytes(os, 0, 1);
    }
    let state = unsafe { &mut *os };
    state.body_storage = 16 * 1024;
    state.lacing_storage = 1024;

    state.body_data = unsafe { malloc(state.body_storage as usize) }.cast();
    state.lacing_vals =
        unsafe { malloc((state.lacing_storage as usize) * size_of::<c_int>()) }.cast();
    state.granule_vals =
        unsafe { malloc((state.lacing_storage as usize) * size_of::<i64>()) }.cast();

    if state.body_data.is_null() || state.lacing_vals.is_null() || state.granule_vals.is_null() {
        unsafe { ogg_stream_clear(os) };
        return -1;
    }

    state.serialno = serialno as c_long;
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_check(os: *mut OggStreamState) -> c_int {
    if os.is_null() || unsafe { (*os).body_data.is_null() } {
        -1
    } else {
        0
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_clear(os: *mut OggStreamState) -> c_int {
    if !os.is_null() {
        unsafe {
            let state = &mut *os;
            if !state.body_data.is_null() {
                free(state.body_data.cast());
            }
            if !state.lacing_vals.is_null() {
                free(state.lacing_vals.cast());
            }
            if !state.granule_vals.is_null() {
                free(state.granule_vals.cast());
            }
            ptr::write_bytes(os, 0, 1);
        }
    }
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_destroy(os: *mut OggStreamState) -> c_int {
    if !os.is_null() {
        unsafe {
            ogg_stream_clear(os);
            free(os.cast());
        }
    }
    0
}

unsafe fn body_expand(os: *mut OggStreamState, needed: c_long) -> bool {
    let state = unsafe { &mut *os };
    if state.body_storage - needed <= state.body_fill {
        let Some(mut body_storage) = state.body_storage.checked_add(needed) else {
            unsafe { ogg_stream_clear(os) };
            return false;
        };
        if body_storage < c_long::MAX - 1024 {
            body_storage += 1024;
        }
        let Ok(alloc_bytes) = usize::try_from(body_storage) else {
            unsafe { ogg_stream_clear(os) };
            return false;
        };
        let ret = unsafe { realloc(state.body_data.cast(), alloc_bytes) }.cast::<u8>();
        if ret.is_null() {
            unsafe { ogg_stream_clear(os) };
            return false;
        }
        state.body_storage = body_storage;
        state.body_data = ret;
    }
    true
}

unsafe fn lacing_expand(os: *mut OggStreamState, needed: c_long) -> bool {
    let state = unsafe { &mut *os };
    if state.lacing_storage - needed <= state.lacing_fill {
        let Some(mut lacing_storage) = state.lacing_storage.checked_add(needed) else {
            unsafe { ogg_stream_clear(os) };
            return false;
        };
        if lacing_storage < c_long::MAX - 32 {
            lacing_storage += 32;
        }
        let Ok(count) = usize::try_from(lacing_storage) else {
            unsafe { ogg_stream_clear(os) };
            return false;
        };
        let Some(lacing_bytes) = count.checked_mul(size_of::<c_int>()) else {
            unsafe { ogg_stream_clear(os) };
            return false;
        };
        let Some(granule_bytes) = count.checked_mul(size_of::<i64>()) else {
            unsafe { ogg_stream_clear(os) };
            return false;
        };
        let ret = unsafe { realloc(state.lacing_vals.cast(), lacing_bytes) }.cast::<c_int>();
        if ret.is_null() {
            unsafe { ogg_stream_clear(os) };
            return false;
        }
        state.lacing_vals = ret;
        let ret = unsafe { realloc(state.granule_vals.cast(), granule_bytes) }.cast::<i64>();
        if ret.is_null() {
            unsafe { ogg_stream_clear(os) };
            return false;
        }
        state.granule_vals = ret;
        state.lacing_storage = lacing_storage;
    }
    true
}

#[inline]
unsafe fn compact_body(state: &mut OggStreamState) {
    if state.body_returned != 0 {
        state.body_fill -= state.body_returned;
        if state.body_fill > 0 {
            unsafe {
                ptr::copy(
                    state.body_data.add(state.body_returned as usize),
                    state.body_data,
                    state.body_fill as usize,
                );
            }
        }
        state.body_returned = 0;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_iovecin(
    os: *mut OggStreamState,
    iov: *mut OggIovec,
    count: c_int,
    e_o_s: c_long,
    granulepos: i64,
) -> c_int {
    if unsafe { ogg_stream_check(os) } != 0 {
        return -1;
    }
    if iov.is_null() {
        return 0;
    }
    if count < 0 {
        return -1;
    }

    let mut bytes: c_long = 0;
    let mut i = 0usize;
    while i < count as usize {
        let len = unsafe { (*iov.add(i)).iov_len };
        let Ok(len_long) = c_long::try_from(len) else {
            return -1;
        };
        let Some(next) = bytes.checked_add(len_long) else {
            return -1;
        };
        bytes = next;
        i += 1;
    }
    let lacing_vals = bytes / 255 + 1;

    unsafe { compact_body(&mut *os) };

    if !unsafe { body_expand(os, bytes) } || !unsafe { lacing_expand(os, lacing_vals) } {
        return -1;
    }

    let state = unsafe { &mut *os };
    let mut i = 0usize;
    while i < count as usize {
        let seg = unsafe { &*iov.add(i) };
        if seg.iov_len > 0 {
            unsafe {
                ptr::copy_nonoverlapping(
                    seg.iov_base.cast::<u8>(),
                    state.body_data.add(state.body_fill as usize),
                    seg.iov_len,
                );
            }
            state.body_fill += seg.iov_len as c_long;
        }
        i += 1;
    }

    let base = state.lacing_fill as usize;
    let full_segs = (lacing_vals - 1) as usize;
    let mut j = 0usize;
    while j < full_segs {
        unsafe {
            *state.lacing_vals.add(base + j) = 255;
            *state.granule_vals.add(base + j) = state.granulepos;
        }
        j += 1;
    }
    unsafe {
        *state.lacing_vals.add(base + full_segs) = (bytes % 255) as c_int;
        state.granulepos = granulepos;
        *state.granule_vals.add(base + full_segs) = granulepos;
        *state.lacing_vals.add(base) |= 0x100;
    }

    state.lacing_fill += lacing_vals;
    state.packetno += 1;
    if e_o_s != 0 {
        state.e_o_s = 1;
    }
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_packetin(os: *mut OggStreamState, op: *mut OggPacket) -> c_int {
    let op = unsafe { &*op };
    let mut iov = OggIovec {
        iov_base: op.packet.cast(),
        iov_len: op.bytes as usize,
    };
    unsafe { ogg_stream_iovecin(os, &mut iov, 1, op.e_o_s, op.granulepos) }
}

unsafe fn flush_inner(
    os: *mut OggStreamState,
    og: *mut OggPage,
    mut force: bool,
    nfill: c_int,
) -> c_int {
    if unsafe { ogg_stream_check(os) } != 0 {
        return 0;
    }
    let state = unsafe { &mut *os };
    let maxvals = state.lacing_fill.min(255) as usize;
    if maxvals == 0 {
        return 0;
    }

    let mut vals = 0usize;
    let mut granule_pos: i64 = -1;

    if state.b_o_s == 0 {
        granule_pos = 0;
        while vals < maxvals {
            let v = unsafe { *state.lacing_vals.add(vals) } & 0xff;
            vals += 1;
            if v < 255 {
                break;
            }
        }
    } else {
        let mut acc: c_long = 0;
        let mut packets_done: c_int = 0;
        let mut packet_just_done: c_int = 0;
        while vals < maxvals {
            if acc > nfill as c_long && packet_just_done >= 4 {
                force = true;
                break;
            }
            let seg = unsafe { *state.lacing_vals.add(vals) } & 0xff;
            acc += seg as c_long;
            if seg < 255 {
                granule_pos = unsafe { *state.granule_vals.add(vals) };
                packets_done += 1;
                packet_just_done = packets_done;
            } else {
                packet_just_done = 0;
            }
            vals += 1;
        }
        if vals == 255 {
            force = true;
        }
    }

    if !force {
        return 0;
    }

    let hdr = state.header.as_mut_ptr();
    unsafe {
        ptr::copy_nonoverlapping(OGG_CAPTURE.as_ptr(), hdr, 4);
        *hdr.add(4) = 0x00;
        let mut flags = 0u8;
        if (*state.lacing_vals & 0x100) == 0 {
            flags |= 0x01;
        }
        if state.b_o_s == 0 {
            flags |= 0x02;
        }
        if state.e_o_s != 0 && state.lacing_fill == vals as c_long {
            flags |= 0x04;
        }
        *hdr.add(5) = flags;
    }
    state.b_o_s = 1;

    unsafe {
        ptr::copy_nonoverlapping(granule_pos.to_le_bytes().as_ptr(), hdr.add(6), 8);
        ptr::copy_nonoverlapping(
            (state.serialno as u32).to_le_bytes().as_ptr(),
            hdr.add(14),
            4,
        );
    }

    if state.pageno == -1 {
        state.pageno = 0;
    }
    let pageno = state.pageno;
    state.pageno = state.pageno.wrapping_add(1);
    unsafe {
        ptr::copy_nonoverlapping((pageno as u32).to_le_bytes().as_ptr(), hdr.add(18), 4);
        ptr::write_bytes(hdr.add(22), 0, 4);
        *hdr.add(26) = vals as u8;
    }

    let mut bytes: c_long = 0;
    let mut i = 0usize;
    while i < vals {
        let seg = (unsafe { *state.lacing_vals.add(i) } & 0xff) as u8;
        unsafe {
            *hdr.add(HEADER_FIXED_LEN + i) = seg;
        }
        bytes += seg as c_long;
        i += 1;
    }

    let og_ref = unsafe { &mut *og };
    state.header_fill = (vals + HEADER_FIXED_LEN) as c_int;
    og_ref.header = hdr;
    og_ref.header_len = state.header_fill as c_long;
    og_ref.body = unsafe { state.body_data.add(state.body_returned as usize) };
    og_ref.body_len = bytes;

    state.lacing_fill -= vals as c_long;
    if state.lacing_fill > 0 {
        let rem = state.lacing_fill as usize;
        unsafe {
            ptr::copy(state.lacing_vals.add(vals), state.lacing_vals, rem);
            ptr::copy(state.granule_vals.add(vals), state.granule_vals, rem);
        }
    }
    state.body_returned += bytes;

    unsafe { ogg_page_checksum_set(og) };
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_flush(os: *mut OggStreamState, og: *mut OggPage) -> c_int {
    unsafe { flush_inner(os, og, true, DEFAULT_PAGE_FILL) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_flush_fill(
    os: *mut OggStreamState,
    og: *mut OggPage,
    nfill: c_int,
) -> c_int {
    unsafe { flush_inner(os, og, true, nfill) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_pageout_fill(
    os: *mut OggStreamState,
    og: *mut OggPage,
    nfill: c_int,
) -> c_int {
    if unsafe { ogg_stream_check(os) } != 0 {
        return 0;
    }
    let state = unsafe { &*os };
    let force = (state.e_o_s != 0 && state.lacing_fill != 0)
        || (state.lacing_fill != 0 && state.b_o_s == 0);
    unsafe { flush_inner(os, og, force, nfill) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_pageout(os: *mut OggStreamState, og: *mut OggPage) -> c_int {
    unsafe { ogg_stream_pageout_fill(os, og, DEFAULT_PAGE_FILL) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_eos(os: *mut OggStreamState) -> c_int {
    if unsafe { ogg_stream_check(os) } != 0 {
        1
    } else {
        unsafe { (*os).e_o_s }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_sync_init(oy: *mut OggSyncState) -> c_int {
    if !oy.is_null() {
        unsafe {
            ptr::write_bytes(oy, 0, 1);
        }
    }
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_sync_clear(oy: *mut OggSyncState) -> c_int {
    if !oy.is_null() {
        unsafe {
            if !(*oy).data.is_null() {
                free((*oy).data.cast());
            }
            ptr::write_bytes(oy, 0, 1);
        }
    }
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_sync_destroy(oy: *mut OggSyncState) -> c_int {
    if !oy.is_null() {
        unsafe {
            ogg_sync_clear(oy);
            free(oy.cast());
        }
    }
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_sync_check(oy: *mut OggSyncState) -> c_int {
    if oy.is_null() || unsafe { (*oy).storage < 0 } {
        -1
    } else {
        0
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_sync_buffer(oy: *mut OggSyncState, size: c_long) -> *mut c_char {
    if unsafe { ogg_sync_check(oy) } != 0 {
        return ptr::null_mut();
    }
    let state = unsafe { &mut *oy };

    if state.returned != 0 {
        state.fill -= state.returned;
        if state.fill > 0 {
            unsafe {
                ptr::copy(
                    state.data.add(state.returned as usize),
                    state.data,
                    state.fill as usize,
                );
            }
        }
        state.returned = 0;
    }

    if size > (state.storage - state.fill) as c_long {
        if size > (c_int::MAX - 4096 - state.fill) as c_long {
            unsafe {
                ogg_sync_clear(oy);
                (*oy).storage = -1;
            }
            return ptr::null_mut();
        }
        let newsize = size + state.fill as c_long + 4096;
        let ret = if !state.data.is_null() {
            unsafe { realloc(state.data.cast(), newsize as usize) }
        } else {
            unsafe { malloc(newsize as usize) }
        }
        .cast::<u8>();
        if ret.is_null() {
            unsafe {
                ogg_sync_clear(oy);
                (*oy).storage = -1;
            }
            return ptr::null_mut();
        }
        state.data = ret;
        state.storage = newsize as c_int;
    }

    if state.data.is_null() {
        ptr::null_mut()
    } else {
        unsafe { state.data.add(state.fill as usize).cast() }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_sync_wrote(oy: *mut OggSyncState, bytes: c_long) -> c_int {
    if bytes < 0 || unsafe { ogg_sync_check(oy) } != 0 {
        return -1;
    }
    let state = unsafe { &mut *oy };
    let Some(next_fill) = (state.fill as c_long).checked_add(bytes) else {
        return -1;
    };
    if next_fill > state.storage as c_long {
        return -1;
    }
    state.fill = next_fill as c_int;
    0
}

unsafe fn sync_fail(state: &mut OggSyncState, page: *const u8, bytes: usize) -> c_long {
    state.headerbytes = 0;
    state.bodybytes = 0;

    let mut offset = 1usize;
    while offset < bytes {
        if unsafe { *page.add(offset) } == b'O' {
            break;
        }
        offset += 1;
    }
    state.returned += offset as c_int;
    -(offset as c_long)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_sync_pageseek(oy: *mut OggSyncState, og: *mut OggPage) -> c_long {
    if unsafe { ogg_sync_check(oy) } != 0 {
        return 0;
    }
    let state = unsafe { &mut *oy };
    let bytes = (state.fill - state.returned) as usize;
    if bytes == 0 || state.data.is_null() {
        return 0;
    }
    let page = unsafe { state.data.add(state.returned as usize) };

    if state.headerbytes == 0 {
        if bytes < HEADER_FIXED_LEN {
            return 0;
        }
        if unsafe {
            *page != OGG_CAPTURE[0]
                || *page.add(1) != OGG_CAPTURE[1]
                || *page.add(2) != OGG_CAPTURE[2]
                || *page.add(3) != OGG_CAPTURE[3]
        } {
            return unsafe { sync_fail(state, page, bytes) };
        }
        let segs = unsafe { *page.add(26) } as usize;
        let headerbytes = segs + HEADER_FIXED_LEN;
        if bytes < headerbytes {
            return 0;
        }
        let mut bodybytes: c_int = 0;
        let mut i = 0usize;
        while i < segs {
            bodybytes += unsafe { *page.add(HEADER_FIXED_LEN + i) } as c_int;
            i += 1;
        }
        state.bodybytes = bodybytes;
        state.headerbytes = headerbytes as c_int;
    }

    let headerbytes = state.headerbytes as usize;
    let bodybytes = state.bodybytes as usize;
    let page_len = headerbytes + bodybytes;
    if page_len > bytes {
        return 0;
    }

    let expected_crc = unsafe { read_u32_le(page.add(22)) };
    let zero_crc = [0u8; 4];
    let mut actual_crc = unsafe { crc::update(0, page, 22) };
    actual_crc = unsafe { crc::update(actual_crc, zero_crc.as_ptr(), 4) };
    actual_crc = unsafe { crc::update(actual_crc, page.add(26), page_len - 26) };
    if actual_crc != expected_crc {
        return unsafe { sync_fail(state, page, bytes) };
    }

    if !og.is_null() {
        let og = unsafe { &mut *og };
        og.header = page;
        og.header_len = headerbytes as c_long;
        og.body = unsafe { page.add(headerbytes) };
        og.body_len = bodybytes as c_long;
    }

    state.unsynced = 0;
    state.returned += page_len as c_int;
    state.headerbytes = 0;
    state.bodybytes = 0;
    page_len as c_long
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_sync_pageout(oy: *mut OggSyncState, og: *mut OggPage) -> c_int {
    if unsafe { ogg_sync_check(oy) } != 0 {
        return 0;
    }
    loop {
        let ret = unsafe { ogg_sync_pageseek(oy, og) };
        if ret > 0 {
            return 1;
        }
        if ret == 0 {
            return 0;
        }
        let state = unsafe { &mut *oy };
        if state.unsynced == 0 {
            state.unsynced = 1;
            return -1;
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_pagein(os: *mut OggStreamState, og: *mut OggPage) -> c_int {
    if unsafe { ogg_stream_check(os) } != 0 {
        return -1;
    }
    let og_ref = unsafe { &*og };
    let header = og_ref.header;
    let mut body = og_ref.body;
    let mut bodysize = og_ref.body_len;

    let version = unsafe { ogg_page_version(og) };
    let continued = unsafe { ogg_page_continued(og) };
    let mut bos = unsafe { ogg_page_bos(og) };
    let eos = unsafe { ogg_page_eos(og) };
    let granulepos = unsafe { ogg_page_granulepos(og) };
    let serialno = unsafe { ogg_page_serialno(og) };
    let pageno = unsafe { ogg_page_pageno(og) };
    let segments = unsafe { *header.add(26) } as usize;

    let state = unsafe { &mut *os };
    unsafe { compact_body(state) };
    let lr = state.lacing_returned;

    if lr != 0 {
        let rem = state.lacing_fill - lr;
        if rem > 0 {
            unsafe {
                ptr::copy(
                    state.lacing_vals.add(lr as usize),
                    state.lacing_vals,
                    rem as usize,
                );
                ptr::copy(
                    state.granule_vals.add(lr as usize),
                    state.granule_vals,
                    rem as usize,
                );
            }
        }
        state.lacing_fill = rem;
        state.lacing_packet -= lr;
        state.lacing_returned = 0;
    }

    if serialno as c_long != state.serialno || version > 0 {
        return -1;
    }

    if !unsafe { lacing_expand(os, (segments + 1) as c_long) } {
        return -1;
    }

    let state = unsafe { &mut *os };
    if pageno != state.pageno {
        let mut i = state.lacing_packet;
        while i < state.lacing_fill {
            state.body_fill -= (unsafe { *state.lacing_vals.add(i as usize) } & 0xff) as c_long;
            i += 1;
        }
        state.lacing_fill = state.lacing_packet;

        if state.pageno != -1 {
            unsafe {
                *state.lacing_vals.add(state.lacing_fill as usize) = 0x400;
            }
            state.lacing_fill += 1;
            state.lacing_packet += 1;
        }
    }

    let mut segptr = 0usize;
    if continued != 0
        && (state.lacing_fill < 1
            || (unsafe { *state.lacing_vals.add((state.lacing_fill - 1) as usize) } & 0xff) < 255)
    {
        bos = 0;
        while segptr < segments {
            let val = unsafe { *header.add(HEADER_FIXED_LEN + segptr) } as c_long;
            body = unsafe { body.add(val as usize) };
            bodysize -= val;
            segptr += 1;
            if val < 255 {
                break;
            }
        }
    }

    if bodysize > 0 {
        if !unsafe { body_expand(os, bodysize) } {
            return -1;
        }
        let state = unsafe { &mut *os };
        unsafe {
            ptr::copy_nonoverlapping(
                body,
                state.body_data.add(state.body_fill as usize),
                bodysize as usize,
            );
        }
        state.body_fill += bodysize;
    }

    let state = unsafe { &mut *os };
    let mut saved: c_long = -1;
    while segptr < segments {
        let val = unsafe { *header.add(HEADER_FIXED_LEN + segptr) } as c_int;
        let idx = state.lacing_fill as usize;
        let mut lacing = val;
        if bos != 0 {
            lacing |= 0x100;
            bos = 0;
        }
        unsafe {
            *state.lacing_vals.add(idx) = lacing;
            *state.granule_vals.add(idx) = -1;
        }
        if val < 255 {
            saved = state.lacing_fill;
        }
        state.lacing_fill += 1;
        segptr += 1;
        if val < 255 {
            state.lacing_packet = state.lacing_fill;
        }
    }

    if saved != -1 {
        unsafe {
            *state.granule_vals.add(saved as usize) = granulepos;
        }
    }

    if eos != 0 {
        state.e_o_s = 1;
        if state.lacing_fill > 0 {
            unsafe {
                *state.lacing_vals.add((state.lacing_fill - 1) as usize) |= 0x200;
            }
        }
    }

    state.pageno = pageno.wrapping_add(1);
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_sync_reset(oy: *mut OggSyncState) -> c_int {
    if unsafe { ogg_sync_check(oy) } != 0 {
        return -1;
    }
    let state = unsafe { &mut *oy };
    state.fill = 0;
    state.returned = 0;
    state.unsynced = 0;
    state.headerbytes = 0;
    state.bodybytes = 0;
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_reset(os: *mut OggStreamState) -> c_int {
    if unsafe { ogg_stream_check(os) } != 0 {
        return -1;
    }
    let state = unsafe { &mut *os };
    state.body_fill = 0;
    state.body_returned = 0;
    state.lacing_fill = 0;
    state.lacing_packet = 0;
    state.lacing_returned = 0;
    state.header_fill = 0;
    state.e_o_s = 0;
    state.b_o_s = 0;
    state.pageno = -1;
    state.packetno = 0;
    state.granulepos = 0;
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_reset_serialno(
    os: *mut OggStreamState,
    serialno: c_int,
) -> c_int {
    if unsafe { ogg_stream_check(os) } != 0 {
        return -1;
    }
    unsafe { ogg_stream_reset(os) };
    unsafe {
        (*os).serialno = serialno as c_long;
    }
    0
}

unsafe fn packetout_inner(os: *mut OggStreamState, op: *mut OggPacket, adv: bool) -> c_int {
    let state = unsafe { &mut *os };
    let mut ptr_idx = state.lacing_returned;
    if state.lacing_packet <= ptr_idx {
        return 0;
    }

    let first = unsafe { *state.lacing_vals.add(ptr_idx as usize) };
    if (first & 0x400) != 0 {
        state.lacing_returned += 1;
        state.packetno += 1;
        return -1;
    }

    if op.is_null() && !adv {
        return 1;
    }

    let mut size = first & 0xff;
    let mut bytes = size as c_long;
    let mut eos = first & 0x200;
    let bos = first & 0x100;

    while size == 255 {
        ptr_idx += 1;
        let val = unsafe { *state.lacing_vals.add(ptr_idx as usize) };
        size = val & 0xff;
        if (val & 0x200) != 0 {
            eos = 0x200;
        }
        bytes += size as c_long;
    }

    if !op.is_null() {
        let op_ref = unsafe { &mut *op };
        op_ref.e_o_s = eos as c_long;
        op_ref.b_o_s = bos as c_long;
        op_ref.packet = unsafe { state.body_data.add(state.body_returned as usize) };
        op_ref.packetno = state.packetno;
        op_ref.granulepos = unsafe { *state.granule_vals.add(ptr_idx as usize) };
        op_ref.bytes = bytes;
    }

    if adv {
        state.body_returned += bytes;
        state.lacing_returned = ptr_idx + 1;
        state.packetno += 1;
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_packetout(
    os: *mut OggStreamState,
    op: *mut OggPacket,
) -> c_int {
    if unsafe { ogg_stream_check(os) } != 0 {
        return 0;
    }
    unsafe { packetout_inner(os, op, true) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_stream_packetpeek(
    os: *mut OggStreamState,
    op: *mut OggPacket,
) -> c_int {
    if unsafe { ogg_stream_check(os) } != 0 {
        return 0;
    }
    unsafe { packetout_inner(os, op, false) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ogg_packet_clear(op: *mut OggPacket) {
    if !op.is_null() {
        unsafe {
            if !(*op).packet.is_null() {
                free((*op).packet.cast());
            }
            ptr::write_bytes(op, 0, 1);
        }
    }
}
