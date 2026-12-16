//! The native and Emscripten front ends expose the same packet API.
//! Only the latter needs to cross a separate linear-memory boundary.
use super::Packet;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg_attr(target_arch="wasm32", wasm_bindgen(js_namespace = ff))]
unsafe extern "C" {
    unsafe fn front_capacity(f: usize) -> u32;
    unsafe fn front_open(
        stream: usize,
        w: u32,
        h: u32,
        mode: u32,
        threads: u32,
        codec: u32,
        delay: u32,
        stock: u32,
    ) -> usize;
    unsafe fn front_resume(f: usize, frame_num: u32);
    unsafe fn front_checkpoint(f: usize);
    unsafe fn front_close(f: usize);
    unsafe fn front_configure(f: usize, software: u32, kernel: u32) -> u32;
    unsafe fn front_data(f: usize) -> usize;
    unsafe fn front_feedback(f: usize, ptr: usize);
    #[cfg(target_arch = "wasm32")]
    fn store(ptr: usize, bytes: &JsValue);
    unsafe fn front_pixels(f: usize);
    #[cfg(not(target_arch = "wasm32"))]
    unsafe fn front_stage_av1(f: usize, dst: *mut u8, len: usize);
    #[cfg(not(target_arch = "wasm32"))]
    unsafe fn front_trailer() -> usize;
    #[cfg(not(target_arch = "wasm32"))]
    unsafe fn front_pack(dst: *mut u32, words: usize) -> i32;
    #[cfg(not(target_arch = "wasm32"))]
    unsafe fn front_decode_into(
        f: usize,
        offset: u32,
        len: u32,
        reset: u32,
        dst: *mut u32,
        words: usize,
    ) -> i32;
    unsafe fn front_decode(f: usize, offset: u32, len: u32, reset: u32) -> i32;
    #[cfg(target_arch = "wasm32")]
    fn upload(bytes: &[u8]) -> usize;
    #[cfg(target_arch = "wasm32")]
    fn download(ptr: usize, bytes: &mut [u8]);
    #[cfg(target_arch = "wasm32")]
    fn release(ptr: usize);
    #[cfg(target_arch = "wasm32")]
    fn write(queue: &JsValue, buffer: &JsValue, ptr: usize, len: usize, key: bool) -> u32;
}

pub struct Front<'a> {
    handle: usize,
    stream: &'a [u8],
    pub capacity: usize,
    pub queued: usize,
    #[cfg(target_arch = "wasm32")]
    input: usize,
    #[cfg(target_arch = "wasm32")]
    scratch: Vec<u8>,
}

impl<'a> Front<'a> {
    pub fn new(
        stream: &'a [u8],
        [w, h]: [u32; 2],
        mode: u32,
        threads: u32,
        codec: super::Codec,
        delay: u32,
        stock: u32,
    ) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let input = stream.as_ptr() as usize;
        #[cfg(target_arch = "wasm32")]
        let input = upload(stream);
        let handle = unsafe { front_open(input, w, h, mode, threads, codec as u32, delay, stock) };
        Self {
            handle,
            queued: 0,
            stream,
            capacity: unsafe { front_capacity(handle) as usize },
            #[cfg(target_arch = "wasm32")]
            input,
            #[cfg(target_arch = "wasm32")]
            scratch: Vec::new(),
        }
    }

    fn validate(&self, p: Packet) {
        assert!(p.offset as usize + p.len as usize + 64 <= self.stream.len());
    }
    // One visible output per packet. The slice bounds how far the decoder can
    // read ahead. End-of-input drains the remaining pictures in order.
    pub fn decode(&mut self, upcoming: &[Packet], mut reset: bool) -> i32 {
        assert!(!upcoming.is_empty());
        if reset {
            self.queued = 0;
        }
        assert!(self.queued <= upcoming.len());
        loop {
            let (offset, len) = if let Some(&packet) = upcoming.get(self.queued) {
                self.validate(packet);
                self.queued += 1;
                (packet.offset, packet.len)
            } else {
                (0, 0)
            };
            let size = unsafe { front_decode(self.handle, offset, len, reset as u32) };
            if size != i32::MIN {
                self.queued -= 1;
                return size;
            }
            reset = false;
        }
    }

    pub fn feedback(&mut self, bytes: &wgpu::BufferView) {
        #[cfg(not(target_arch = "wasm32"))]
        let ptr = bytes.as_ptr() as usize;
        #[cfg(target_arch = "wasm32")]
        let ptr = unsafe { front_data(self.handle) };
        #[cfg(target_arch = "wasm32")]
        store(ptr, bytes.as_uint8array().as_ref());
        unsafe { front_feedback(self.handle, ptr) }
    }

    pub fn resume(&mut self, frame_num: usize) {
        unsafe { front_resume(self.handle, frame_num as u32) };
    }

    pub fn check_checkpoint(&self) {
        unsafe { front_checkpoint(self.handle) };
    }

    pub fn configure(&mut self, software: bool, kernel: u32) -> u32 {
        unsafe { front_configure(self.handle, software as u32, kernel) }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn stage_av1(&self, mut view: wgpu::QueueWriteBufferView) {
        // The C bridge checks the exact size and only writes within this view.
        let ptr = view.slice(..).as_raw_element_ptr().as_ptr();
        unsafe { front_stage_av1(self.handle, ptr, view.len()) };
    }

    pub fn pack_pixels(&mut self) {
        unsafe { front_pixels(self.handle) }
    }
    pub fn pixels(&mut self, len: usize) -> &[u8] {
        self.pack_pixels();
        self.bytes(len)
    }

    // Upload directly from the entropy decoder's heap, avoiding a second
    // copy into the Rust WASM module. The header contains the dispatch count.
    #[cfg(target_arch = "wasm32")]
    pub fn write_to(
        &self,
        queue: &wgpu::Queue,
        buffer: &wgpu::Buffer,
        len: usize,
        key: bool,
    ) -> u32 {
        write(
            queue.as_webgpu().unwrap().as_ref(),
            buffer.as_webgpu().unwrap().as_ref(),
            unsafe { front_data(self.handle) },
            len,
            key,
        )
    }

    pub fn bytes(&mut self, len: usize) -> &[u8] {
        assert!(len <= self.capacity);
        let ptr = unsafe { front_data(self.handle) };
        #[cfg(not(target_arch = "wasm32"))]
        unsafe {
            std::slice::from_raw_parts(ptr as *const u8, len)
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.scratch.resize(len, 0);
            download(ptr, &mut self.scratch);
            &self.scratch
        }
    }
}

impl Drop for Front<'_> {
    fn drop(&mut self) {
        unsafe { front_close(self.handle) };
        #[cfg(target_arch = "wasm32")]
        release(self.input);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct Slot {
    words: Vec<u32>,
    status: i32,
}

#[cfg(not(target_arch = "wasm32"))]
impl Slot {
    pub fn new(capacity: usize) -> Self {
        Self {
            words: vec![0; capacity + unsafe { front_trailer() }],
            status: 0,
        }
    }

    pub fn decode(&mut self, front: &mut Front, p: Packet, reset: bool) {
        front.validate(p);
        self.status = unsafe {
            front_decode_into(
                front.handle,
                p.offset,
                p.len,
                reset as u32,
                self.words.as_mut_ptr(),
                self.words.len(),
            )
        };
    }

    // Only the consumer thread touches the arena until it returns the slot.
    pub fn pack(&mut self) -> (bool, &[u8], usize) {
        let status = std::mem::take(&mut self.status);
        assert_ne!(status, 0, "slot has no decoded packet");
        let len = if status > 0 {
            unsafe { front_pack(self.words.as_mut_ptr(), self.words.len()) as usize }
        } else {
            status.unsigned_abs() as usize
        };
        (status < 0, bytemuck::cast_slice(&self.words), len)
    }
}
