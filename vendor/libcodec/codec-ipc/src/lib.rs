// SPDX-License-Identifier: MIT

use iceoryx2::{prelude::*, sample::Sample, service::port_factory::publish_subscribe::PortFactory};
use std::io::{self, Read, Write};

pub type VideoService = ipc_threadsafe::Service;
pub type VideoSample = Sample<VideoService, [u8], u32>;

// The header is the packed RGB48 row stride. Pixel bytes live only in shared memory.
pub fn video_channel(
    node: &Node<VideoService>,
    name: &str,
) -> Result<PortFactory<VideoService, [u8], u32>, String> {
    let name = ServiceName::new(name).map_err(|error| error.to_string())?;
    node.service_builder(&name)
        .publish_subscribe::<[u8]>()
        .user_header::<u32>()
        .max_publishers(1)
        .max_subscribers(1)
        .subscriber_max_buffer_size(1)
        .subscriber_max_borrowed_samples(6)
        .enable_safe_overflow(false)
        .open_or_create()
        .map_err(|error| error.to_string())
}

pub use iceoryx2::{
    node::{Node, NodeBuilder},
    port::subscriber::Subscriber,
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub rate_num: u32,
    pub rate_den: u32,
    pub frames: u64,
}

impl VideoInfo {
    pub fn write(self, mut writer: impl Write) -> io::Result<()> {
        for value in [self.width, self.height, self.rate_num, self.rate_den] {
            writer.write_all(&value.to_le_bytes())?;
        }
        writer.write_all(&self.frames.to_le_bytes())
    }

    pub fn read(mut reader: impl Read) -> io::Result<Self> {
        let mut read32 = || {
            let mut bytes = [0; 4];
            reader.read_exact(&mut bytes)?;
            Ok::<_, io::Error>(u32::from_le_bytes(bytes))
        };
        let (width, height, rate_num, rate_den) = (read32()?, read32()?, read32()?, read32()?);
        let mut frames = [0; 8];
        reader.read_exact(&mut frames)?;
        Ok(Self {
            width,
            height,
            rate_num,
            rate_den,
            frames: u64::from_le_bytes(frames),
        })
    }
}
