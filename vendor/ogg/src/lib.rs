#![no_std]
#![allow(clippy::missing_safety_doc)]

use core::ffi::{c_int, c_long, c_void};

mod bitwise;
mod crc;
mod framing;

pub use bitwise::*;
pub use framing::*;

unsafe extern "C" {
    pub(crate) fn malloc(size: usize) -> *mut c_void;
    pub(crate) fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    pub(crate) fn free(ptr: *mut c_void);
}

#[repr(C)]
pub struct OggIovec {
    pub iov_base: *mut c_void,
    pub iov_len: usize,
}

#[repr(C)]
pub struct OggpackBuffer {
    pub endbyte: c_long,
    pub endbit: c_int,
    pub buffer: *mut u8,
    pub ptr: *mut u8,
    pub storage: c_long,
}

#[repr(C)]
pub struct OggPage {
    pub header: *mut u8,
    pub header_len: c_long,
    pub body: *mut u8,
    pub body_len: c_long,
}

#[repr(C)]
pub struct OggStreamState {
    pub body_data: *mut u8,
    pub body_storage: c_long,
    pub body_fill: c_long,
    pub body_returned: c_long,

    pub lacing_vals: *mut c_int,
    pub granule_vals: *mut i64,
    pub lacing_storage: c_long,
    pub lacing_fill: c_long,
    pub lacing_packet: c_long,
    pub lacing_returned: c_long,

    pub header: [u8; 282],
    pub header_fill: c_int,

    pub e_o_s: c_int,
    pub b_o_s: c_int,
    pub serialno: c_long,
    pub pageno: c_long,
    pub packetno: i64,
    pub granulepos: i64,
}

#[repr(C)]
pub struct OggPacket {
    pub packet: *mut u8,
    pub bytes: c_long,
    pub b_o_s: c_long,
    pub e_o_s: c_long,
    pub granulepos: i64,
    pub packetno: i64,
}

#[repr(C)]
pub struct OggSyncState {
    pub data: *mut u8,
    pub storage: c_int,
    pub fill: c_int,
    pub returned: c_int,

    pub unsynced: c_int,
    pub headerbytes: c_int,
    pub bodybytes: c_int,
}
