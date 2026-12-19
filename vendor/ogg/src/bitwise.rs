use core::ffi::{c_int, c_long, c_ulong, c_void};
use core::ptr;

use crate::{OggpackBuffer, free, malloc, realloc};

const BUFFER_INCREMENT: c_long = 256;

#[inline]
fn bit_mask(bits: c_int) -> u32 {
    if bits <= 0 {
        0
    } else {
        u32::MAX >> (32 - bits as u32)
    }
}

#[inline]
unsafe fn set_overflow(b: &mut OggpackBuffer) {
    b.ptr = ptr::null_mut();
    b.endbyte = b.storage;
    b.endbit = 1;
}

unsafe fn writetrunc_inner<const MSB: bool>(b: *mut OggpackBuffer, bits: c_long) {
    let b = unsafe { &mut *b };
    if b.ptr.is_null() {
        return;
    }
    let bytes = bits >> 3;
    let rem = (bits - bytes * 8) as u32;
    let ptr = unsafe { b.buffer.offset(bytes as isize) };
    b.ptr = ptr;
    b.endbit = rem as c_int;
    b.endbyte = bytes;
    let mask = if MSB {
        !(0xffu8 >> rem)
    } else {
        (1u8 << rem) - 1
    };
    unsafe {
        *ptr &= mask;
    }
}

unsafe fn write_inner<const MSB: bool>(b: *mut OggpackBuffer, value: c_ulong, bits: c_int) {
    let b_ref = unsafe { &mut *b };
    if !(0..=32).contains(&bits) {
        unsafe { oggpack_writeclear(b) };
        return;
    }
    if b_ref.endbyte >= b_ref.storage - 4 {
        if b_ref.ptr.is_null() {
            return;
        }
        let Some(new_storage) = b_ref.storage.checked_add(BUFFER_INCREMENT) else {
            unsafe { oggpack_writeclear(b) };
            return;
        };
        let ret = unsafe { realloc(b_ref.buffer.cast(), new_storage as usize) }.cast::<u8>();
        if ret.is_null() {
            unsafe { oggpack_writeclear(b) };
            return;
        }
        b_ref.buffer = ret;
        b_ref.storage = new_storage;
        b_ref.ptr = unsafe { b_ref.buffer.add(b_ref.endbyte as usize) };
    }

    let endbit = b_ref.endbit as u32;
    let total = bits + b_ref.endbit;
    let masked = u64::from((value as u32) & bit_mask(bits));
    let p = b_ref.ptr;

    if MSB {
        let shifted = (masked << (40 - bits as u32)) >> endbit;
        unsafe {
            *p |= (shifted >> 32) as u8;
            if total >= 8 {
                *p.add(1) = (shifted >> 24) as u8;
                if total >= 16 {
                    *p.add(2) = (shifted >> 16) as u8;
                    if total >= 24 {
                        *p.add(3) = (shifted >> 8) as u8;
                        if total >= 32 {
                            *p.add(4) = shifted as u8;
                        }
                    }
                }
            }
        }
    } else {
        let shifted = masked << endbit;
        unsafe {
            *p |= shifted as u8;
            if total >= 8 {
                *p.add(1) = (shifted >> 8) as u8;
                if total >= 16 {
                    *p.add(2) = (shifted >> 16) as u8;
                    if total >= 24 {
                        *p.add(3) = (shifted >> 24) as u8;
                        if total >= 32 {
                            *p.add(4) = (shifted >> 32) as u8;
                        }
                    }
                }
            }
        }
    }

    let adv = (total / 8) as usize;
    b_ref.endbyte += adv as c_long;
    b_ref.ptr = unsafe { p.add(adv) };
    b_ref.endbit = total & 7;
}

unsafe fn writealign_inner<const MSB: bool>(b: *mut OggpackBuffer) {
    let bits = 8 - unsafe { (*b).endbit };
    if bits < 8 {
        unsafe { write_inner::<MSB>(b, 0, bits) };
    }
}

unsafe fn writecopy_inner<const MSB: bool>(
    b: *mut OggpackBuffer,
    source: *mut c_void,
    bits: c_long,
) {
    if bits < 0 {
        unsafe { oggpack_writeclear(b) };
        return;
    }
    let b_ref = unsafe { &mut *b };
    let src = source.cast::<u8>();
    let bytes = bits / 8;
    let Some(pbytes) = (b_ref.endbit as c_long).checked_add(bits).map(|v| v / 8) else {
        unsafe { oggpack_writeclear(b) };
        return;
    };
    let rem_bits = (bits - bytes * 8) as c_int;

    let Some(needed_end) = b_ref.endbyte.checked_add(pbytes) else {
        unsafe { oggpack_writeclear(b) };
        return;
    };
    if needed_end >= b_ref.storage {
        if b_ref.ptr.is_null() {
            unsafe { oggpack_writeclear(b) };
            return;
        }
        let Some(new_storage) = needed_end.checked_add(BUFFER_INCREMENT) else {
            unsafe { oggpack_writeclear(b) };
            return;
        };
        let ret = unsafe { realloc(b_ref.buffer.cast(), new_storage as usize) }.cast::<u8>();
        if ret.is_null() {
            unsafe { oggpack_writeclear(b) };
            return;
        }
        b_ref.storage = new_storage;
        b_ref.buffer = ret;
        b_ref.ptr = unsafe { b_ref.buffer.add(b_ref.endbyte as usize) };
    }

    if b_ref.endbit != 0 {
        let mut i = 0;
        while i < bytes {
            let byte = unsafe { *src.add(i as usize) };
            unsafe { write_inner::<MSB>(b, byte as c_ulong, 8) };
            i += 1;
        }
    } else {
        if bytes > 0 {
            unsafe {
                ptr::copy(src, b_ref.ptr, bytes as usize);
                b_ref.ptr = b_ref.ptr.add(bytes as usize);
            }
            b_ref.endbyte += bytes;
        }
        unsafe {
            *b_ref.ptr = 0;
        }
    }

    if rem_bits != 0 {
        let last = unsafe { *src.add(bytes as usize) };
        let val = if MSB {
            last >> (8 - rem_bits as u32)
        } else {
            last
        };
        unsafe { write_inner::<MSB>(b, val as c_ulong, rem_bits) };
    }
}

unsafe fn look_inner<const MSB: bool>(b: &OggpackBuffer, bits: c_int) -> Option<u32> {
    if !(0..=32).contains(&bits) {
        return None;
    }
    let total = bits + b.endbit;
    let need_bytes = i64::from((total + 7) >> 3);
    if i64::from(b.endbyte) > i64::from(b.storage) - need_bytes {
        return None;
    }
    if total == 0 {
        return Some(0);
    }

    let p = b.ptr;
    let endbit = b.endbit as u32;
    if MSB {
        let mut acc = u64::from(unsafe { *p }) << (24 + endbit);
        if total > 8 {
            acc |= u64::from(unsafe { *p.add(1) }) << (16 + endbit);
            if total > 16 {
                acc |= u64::from(unsafe { *p.add(2) }) << (8 + endbit);
                if total > 24 {
                    acc |= u64::from(unsafe { *p.add(3) }) << endbit;
                    if total > 32 && endbit != 0 {
                        acc |= u64::from(unsafe { *p.add(4) }) >> (8 - endbit);
                    }
                }
            }
        }
        let ret = acc as u32;
        Some(if bits == 0 {
            0
        } else {
            ret >> (32 - bits as u32)
        })
    } else {
        let mut acc = u64::from(unsafe { *p }) >> endbit;
        if total > 8 {
            acc |= u64::from(unsafe { *p.add(1) }) << (8 - endbit);
            if total > 16 {
                acc |= u64::from(unsafe { *p.add(2) }) << (16 - endbit);
                if total > 24 {
                    acc |= u64::from(unsafe { *p.add(3) }) << (24 - endbit);
                    if total > 32 && endbit != 0 {
                        acc |= u64::from(unsafe { *p.add(4) }) << (32 - endbit);
                    }
                }
            }
        }
        Some((acc as u32) & bit_mask(bits))
    }
}

unsafe fn read_inner<const MSB: bool>(b: *mut OggpackBuffer, bits: c_int) -> c_long {
    let b = unsafe { &mut *b };
    let Some(val) = (unsafe { look_inner::<MSB>(b, bits) }) else {
        unsafe { set_overflow(b) };
        return -1;
    };
    let total = bits + b.endbit;
    if total > 0 {
        let adv = (total / 8) as usize;
        b.ptr = unsafe { b.ptr.add(adv) };
        b.endbyte += adv as c_long;
        b.endbit = total & 7;
    }
    val as c_ulong as c_long
}

unsafe fn look1_inner<const MSB: bool>(b: *mut OggpackBuffer) -> c_long {
    let b = unsafe { &*b };
    if b.endbyte >= b.storage {
        return -1;
    }
    let shift = if MSB { 7 - b.endbit } else { b.endbit } as u32;
    ((unsafe { *b.ptr } >> shift) & 1) as c_long
}

unsafe fn read1_inner<const MSB: bool>(b: *mut OggpackBuffer) -> c_long {
    let ret = unsafe { look1_inner::<MSB>(b) };
    if ret < 0 {
        unsafe { set_overflow(&mut *b) };
        return -1;
    }
    unsafe { oggpack_adv1(b) };
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_writeinit(b: *mut OggpackBuffer) {
    unsafe {
        ptr::write_bytes(b, 0, 1);
        let buf = malloc(BUFFER_INCREMENT as usize).cast::<u8>();
        (*b).buffer = buf;
        (*b).ptr = buf;
        if buf.is_null() {
            return;
        }
        *buf = 0;
        (*b).storage = BUFFER_INCREMENT;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_writeinit(b: *mut OggpackBuffer) {
    unsafe { oggpack_writeinit(b) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_writecheck(b: *mut OggpackBuffer) -> c_int {
    let b = unsafe { &*b };
    if b.ptr.is_null() || b.storage == 0 {
        -1
    } else {
        0
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_writecheck(b: *mut OggpackBuffer) -> c_int {
    unsafe { oggpack_writecheck(b) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_writetrunc(b: *mut OggpackBuffer, bits: c_long) {
    unsafe { writetrunc_inner::<false>(b, bits) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_writetrunc(b: *mut OggpackBuffer, bits: c_long) {
    unsafe { writetrunc_inner::<true>(b, bits) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_write(b: *mut OggpackBuffer, value: c_ulong, bits: c_int) {
    unsafe { write_inner::<false>(b, value, bits) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_write(b: *mut OggpackBuffer, value: c_ulong, bits: c_int) {
    unsafe { write_inner::<true>(b, value, bits) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_writealign(b: *mut OggpackBuffer) {
    unsafe { writealign_inner::<false>(b) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_writealign(b: *mut OggpackBuffer) {
    unsafe { writealign_inner::<true>(b) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_writecopy(
    b: *mut OggpackBuffer,
    source: *mut c_void,
    bits: c_long,
) {
    unsafe { writecopy_inner::<false>(b, source, bits) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_writecopy(
    b: *mut OggpackBuffer,
    source: *mut c_void,
    bits: c_long,
) {
    unsafe { writecopy_inner::<true>(b, source, bits) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_reset(b: *mut OggpackBuffer) {
    let b = unsafe { &mut *b };
    if b.ptr.is_null() {
        return;
    }
    b.ptr = b.buffer;
    unsafe {
        *b.buffer = 0;
    }
    b.endbit = 0;
    b.endbyte = 0;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_reset(b: *mut OggpackBuffer) {
    unsafe { oggpack_reset(b) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_writeclear(b: *mut OggpackBuffer) {
    unsafe {
        if !(*b).buffer.is_null() {
            free((*b).buffer.cast());
        }
        ptr::write_bytes(b, 0, 1);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_writeclear(b: *mut OggpackBuffer) {
    unsafe { oggpack_writeclear(b) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_readinit(b: *mut OggpackBuffer, buf: *mut u8, bytes: c_int) {
    unsafe {
        ptr::write_bytes(b, 0, 1);
        (*b).buffer = buf;
        (*b).ptr = buf;
        (*b).storage = bytes as c_long;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_readinit(b: *mut OggpackBuffer, buf: *mut u8, bytes: c_int) {
    unsafe { oggpack_readinit(b, buf, bytes) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_look(b: *mut OggpackBuffer, bits: c_int) -> c_long {
    match unsafe { look_inner::<false>(&*b, bits) } {
        Some(v) => v as c_ulong as c_long,
        None => -1,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_look(b: *mut OggpackBuffer, bits: c_int) -> c_long {
    match unsafe { look_inner::<true>(&*b, bits) } {
        Some(v) => v as c_ulong as c_long,
        None => -1,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_look1(b: *mut OggpackBuffer) -> c_long {
    unsafe { look1_inner::<false>(b) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_look1(b: *mut OggpackBuffer) -> c_long {
    unsafe { look1_inner::<true>(b) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_adv(b: *mut OggpackBuffer, bits: c_int) {
    let b = unsafe { &mut *b };
    let total = i64::from(bits) + i64::from(b.endbit);
    let need_bytes = (total + 7) >> 3;
    if i64::from(b.endbyte) > i64::from(b.storage) - need_bytes {
        unsafe { set_overflow(b) };
        return;
    }
    let adv = total / 8;
    b.ptr = unsafe { b.ptr.offset(adv as isize) };
    b.endbyte += adv as c_long;
    b.endbit = (total & 7) as c_int;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_adv(b: *mut OggpackBuffer, bits: c_int) {
    unsafe { oggpack_adv(b, bits) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_adv1(b: *mut OggpackBuffer) {
    let b = unsafe { &mut *b };
    b.endbit += 1;
    if b.endbit > 7 {
        b.endbit = 0;
        b.ptr = unsafe { b.ptr.add(1) };
        b.endbyte += 1;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_adv1(b: *mut OggpackBuffer) {
    unsafe { oggpack_adv1(b) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_read(b: *mut OggpackBuffer, bits: c_int) -> c_long {
    unsafe { read_inner::<false>(b, bits) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_read(b: *mut OggpackBuffer, bits: c_int) -> c_long {
    unsafe { read_inner::<true>(b, bits) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_read1(b: *mut OggpackBuffer) -> c_long {
    unsafe { read1_inner::<false>(b) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_read1(b: *mut OggpackBuffer) -> c_long {
    unsafe { read1_inner::<true>(b) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_bytes(b: *mut OggpackBuffer) -> c_long {
    let b = unsafe { &*b };
    b.endbyte + ((b.endbit + 7) / 8) as c_long
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_bytes(b: *mut OggpackBuffer) -> c_long {
    unsafe { oggpack_bytes(b) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_bits(b: *mut OggpackBuffer) -> c_long {
    let b = unsafe { &*b };
    b.endbyte * 8 + b.endbit as c_long
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_bits(b: *mut OggpackBuffer) -> c_long {
    unsafe { oggpack_bits(b) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpack_get_buffer(b: *mut OggpackBuffer) -> *mut u8 {
    unsafe { (*b).buffer }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn oggpackB_get_buffer(b: *mut OggpackBuffer) -> *mut u8 {
    unsafe { oggpack_get_buffer(b) }
}
