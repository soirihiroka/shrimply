// SPDX-License-Identifier: MIT

use shrimply_codec_ipc::{
    CUDA_MEMORY_HANDLE_BYTES, FRAME_PADDING, NodeBuilder, RGB48_BYTES_PER_PIXEL, VideoInfo,
    VideoService, provider_path, video_channel,
};
use std::{
    env,
    ffi::{CString, c_char, c_void},
    io::{self, Read, Write},
    path::Path,
    ptr,
};

struct Clip<'a> {
    handle: *mut c_void,
    close: libloading::Symbol<'a, unsafe extern "C" fn(*mut c_void)>,
}

impl Drop for Clip<'_> {
    fn drop(&mut self) {
        unsafe { (self.close)(self.handle) };
    }
}

pub fn run(codecs: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let [name, codec, filename] = env::args_os()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "Expected channel name, codec and media path")?;
    let name = name.to_str().ok_or("Invalid codec channel name")?;
    let path = Path::new(&filename);
    let codec = codec.to_str().ok_or("Invalid codec name")?;
    if !codecs.contains(&codec) {
        return Err("This worker cannot decode the requested codec".into());
    }
    let cuda = codec == "r3d-cuda";
    let library_path =
        provider_path(&env::current_exe()?, codec).ok_or("Vendor video codec is unavailable")?;
    let library = unsafe { libloading::Library::new(&library_path) }
        .map_err(|error| format!("Could not load {}: {error}", library_path.display()))?;
    let open = unsafe {
        library
            .get::<unsafe extern "C" fn(*const c_char, *mut *mut c_void, *mut VideoInfo) -> i32>(
                b"shrimply_video_open_v1\0",
            )?
    };
    let read = unsafe {
        library.get::<unsafe extern "C" fn(*mut c_void, u64, *mut u8, usize) -> i32>(
            b"shrimply_video_read_v1\0",
        )?
    };
    let close = unsafe { library.get(b"shrimply_video_close_v1\0")? };
    let read_cuda = cuda
        .then(|| unsafe {
            library.get::<unsafe extern "C" fn(*mut c_void, u64, *const u8, u32) -> i32>(
                b"shrimply_video_read_cuda_v1\0",
            )
        })
        .transpose()?;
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
        .checked_mul(RGB48_BYTES_PER_PIXEL)
        .ok_or("Video stride out of range")?;
    let size = (row as usize)
        .checked_mul(info.height as usize)
        .filter(|size| *size != 0 && *size <= isize::MAX as usize - FRAME_PADDING)
        .ok_or("Video plane out of range")?;
    if info.frames == 0 || info.rate_num == 0 || info.rate_den == 0 {
        return Err("Vendor reported invalid video duration".into());
    }
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    info.write(&mut output)?;
    output.flush()?;
    let service = if cuda {
        None
    } else {
        let node = NodeBuilder::new().create::<VideoService>()?;
        Some((video_channel(&node, name)?, node))
    };
    let mut publisher = None;
    loop {
        let mut command = [0; 8];
        match input.read_exact(&mut command) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(error) => return Err(error.into()),
        }
        let index = u64::from_le_bytes(command);
        if let Some(read_cuda) = &read_cuda {
            let mut pitch = [0; 4];
            input.read_exact(&mut pitch)?;
            let mut destination = [0; CUDA_MEMORY_HANDLE_BYTES];
            input.read_exact(&mut destination)?;
            let status = unsafe {
                read_cuda(
                    clip.handle,
                    index,
                    destination.as_ptr(),
                    u32::from_le_bytes(pitch),
                )
            };
            if status != 0 {
                return Err(
                    format!("Vendor could not decode CUDA frame {index} ({status})").into(),
                );
            }
        } else if let Some((service, _node)) = &service {
            if publisher.is_none() {
                publisher = Some(
                    service
                        .publisher_builder()
                        .initial_max_slice_len(size + FRAME_PADDING)
                        .create()?,
                );
            }
            let publisher = publisher.as_ref().expect("codec publisher initialized");
            let mut sample = publisher.loan_slice_uninit(size + FRAME_PADDING)?;
            let status = unsafe {
                read(
                    clip.handle,
                    index,
                    sample.payload_mut().as_mut_ptr().cast(),
                    size,
                )
            };
            if status != 0 {
                return Err(format!("Vendor could not decode frame {index} ({status})").into());
            }
            sample.payload_mut()[size..].fill(std::mem::MaybeUninit::new(0));
            // A successful provider call initialized the pixels. The remaining bytes are padding.
            if unsafe { sample.assume_init() }.send()? != 1 {
                return Err("Vendor video has no receiver".into());
            }
        }
        output.write_all(&[1])?;
        output.flush()?;
    }
    Ok(())
}
