// SPDX-License-Identifier: MIT

use shrimply_codec_ipc::{NodeBuilder, VideoInfo, VideoService, video_channel};
use std::{
    env,
    ffi::{CString, c_char, c_void},
    io::{self, Read, Write},
    path::Path,
    ptr,
};

#[repr(C)]
#[derive(Default)]
struct Frame {
    data: *const u8,
    size: usize,
    stride: u32,
    owner: *mut c_void,
    release: Option<unsafe extern "C" fn(*mut c_void)>,
}

impl Drop for Frame {
    fn drop(&mut self) {
        if let Some(release) = self.release {
            unsafe { release(self.owner) };
        }
    }
}

struct Clip<'a> {
    handle: *mut c_void,
    close: libloading::Symbol<'a, unsafe extern "C" fn(*mut c_void)>,
}

impl Drop for Clip<'_> {
    fn drop(&mut self) {
        unsafe { (self.close)(self.handle) };
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let [name, filename] = env::args_os()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "Expected channel name and media path")?;
    let name = name.to_str().ok_or("Invalid codec channel name")?;
    let path = Path::new(&filename);
    let codec = match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("braw") => "libshrimply-braw.so",
        Some("r3d") => "libshrimply-red.so",
        _ => return Err("Unsupported vendor video file".into()),
    };
    let library_path = env::current_exe()?.with_file_name(codec);
    let library = unsafe { libloading::Library::new(&library_path) }
        .map_err(|error| format!("Could not load {}: {error}", library_path.display()))?;
    let open = unsafe {
        library
            .get::<unsafe extern "C" fn(*const c_char, *mut *mut c_void, *mut VideoInfo) -> i32>(
                b"shrimply_video_open_v1\0",
            )?
    };
    let read = unsafe {
        library.get::<unsafe extern "C" fn(*mut c_void, u64, *mut Frame) -> i32>(
            b"shrimply_video_read_v1\0",
        )?
    };
    let close = unsafe { library.get(b"shrimply_video_close_v1\0")? };
    let filename = CString::new(path.to_str().ok_or("Vendor video path must be UTF-8")?)?;
    let mut handle = ptr::null_mut();
    let mut info = VideoInfo::default();
    let status = unsafe { open(filename.as_ptr(), &mut handle, &mut info) };
    if status != 0 || handle.is_null() {
        return Err(format!("Vendor could not open video ({status})").into());
    }
    let clip = Clip { handle, close };
    let row = info
        .width
        .checked_mul(6)
        .ok_or("Video stride out of range")?;
    // Leave room for vendor row alignment without overallocating for every raw mode.
    let max_size = (row as usize)
        .checked_next_multiple_of(256)
        .and_then(|stride| stride.checked_mul(info.height as usize))
        .filter(|size| *size != 0 && *size <= isize::MAX as usize)
        .ok_or("Video plane out of range")?;
    if info.frames == 0 || info.rate_num == 0 || info.rate_den == 0 {
        return Err("Vendor reported invalid video duration".into());
    }
    let node = NodeBuilder::new().create::<VideoService>()?;
    let service = video_channel(&node, name)?;
    let publisher = service
        .publisher_builder()
        .initial_max_slice_len(max_size)
        .create()?;
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    info.write(&mut output)?;
    output.flush()?;
    loop {
        let mut command = [0; 8];
        match input.read_exact(&mut command) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(error.into()),
        }
        let index = u64::from_le_bytes(command);
        let mut frame = Frame::default();
        let status = unsafe { read(clip.handle, index, &mut frame) };
        if status != 0 || frame.data.is_null() || frame.release.is_none() || frame.stride < row {
            return Err(format!("Vendor could not decode frame {index} ({status})").into());
        }
        let size = (frame.stride as usize)
            .checked_mul(info.height as usize)
            .filter(|size| *size <= frame.size.min(max_size))
            .ok_or("Invalid vendor video plane size")?;
        let bytes = unsafe { std::slice::from_raw_parts(frame.data, size) };
        let mut sample = publisher.loan_slice_uninit(size)?;
        *sample.user_header_mut() = frame.stride;
        if sample.write_from_slice(bytes).send()? != 1 {
            return Err("Vendor video has no receiver".into());
        }
        output.write_all(&[1])?;
        output.flush()?;
    }
    Ok(())
}
