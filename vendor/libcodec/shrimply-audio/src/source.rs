// SPDX-License-Identifier: LGPL-3.0-or-later

//! Random-access byte source backing container indexing and packet reads.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

/// Threshold below which pure-audio streams read into memory for zero-syscall seeks.
pub const IN_MEMORY_THRESHOLD: u64 = 32 * 1024 * 1024;

/// A random-access byte stream independent of the local filesystem.
pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

enum Backing {
    Shared(Arc<[u8]>),
    Owned(Vec<u8>),
    #[cfg(unix)]
    File {
        file: File,
        len: u64,
    },
    Reader {
        reader: Box<dyn ReadSeek>,
        len: u64,
        pos: u64,
    },
}

/// Fast random-access source with reusable scratch buffer for zero-allocation packet reads.
pub struct MediaSource {
    backing: Backing,
    scratch: Vec<u8>,
}

impl MediaSource {
    pub fn from_bytes(bytes: impl Into<Arc<[u8]>>) -> Self {
        Self {
            backing: Backing::Shared(bytes.into()),
            scratch: Vec::new(),
        }
    }

    pub fn open_file(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        #[cfg(unix)]
        {
            // Keep uncompressed PCM containers (WAV/RF64/AIFF/AIFC) file-backed so opening never
            // allocates or page-faults multi-MB buffers; `pread` reads straight from OS page cache.
            if len > 256 * 1024 {
                let mut magic = [0u8; 12];
                if file.read_exact(&mut magic).is_ok() {
                    let is_pcm_container = ((&magic[0..4] == b"RIFF" || &magic[0..4] == b"RF64")
                        && &magic[8..12] == b"WAVE")
                        || (&magic[0..4] == b"FORM"
                            && (&magic[8..12] == b"AIFF" || &magic[8..12] == b"AIFC"));
                    if is_pcm_container {
                        return Ok(Self {
                            backing: Backing::File { file, len },
                            scratch: Vec::new(),
                        });
                    }
                    file.seek(SeekFrom::Start(0))?;
                }
            }
        }
        if len <= IN_MEMORY_THRESHOLD {
            let mut bytes = Vec::with_capacity(len as usize);
            file.read_to_end(&mut bytes)?;
            return Ok(Self {
                backing: Backing::Owned(bytes),
                scratch: Vec::new(),
            });
        }
        #[cfg(unix)]
        {
            Ok(Self {
                backing: Backing::File { file, len },
                scratch: Vec::new(),
            })
        }
        #[cfg(not(unix))]
        {
            Ok(Self {
                backing: Backing::Reader {
                    reader: Box::new(file),
                    len,
                    pos: 0,
                },
                scratch: Vec::new(),
            })
        }
    }

    pub fn from_reader(mut reader: Box<dyn ReadSeek>) -> io::Result<Self> {
        let len = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(0))?;
        if len <= IN_MEMORY_THRESHOLD {
            let mut bytes = Vec::with_capacity(len as usize);
            reader.read_to_end(&mut bytes)?;
            return Ok(Self {
                backing: Backing::Owned(bytes),
                scratch: Vec::new(),
            });
        }
        Ok(Self {
            backing: Backing::Reader {
                reader,
                len,
                pos: 0,
            },
            scratch: Vec::new(),
        })
    }

    #[inline]
    pub fn len(&self) -> u64 {
        match &self.backing {
            Backing::Shared(bytes) => bytes.len() as u64,
            Backing::Owned(bytes) => bytes.len() as u64,
            #[cfg(unix)]
            Backing::File { len, .. } => *len,
            Backing::Reader { len, .. } => *len,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Direct zero-copy view when backed by memory.
    #[inline]
    pub fn as_slice(&self) -> Option<&[u8]> {
        match &self.backing {
            Backing::Shared(bytes) => Some(bytes),
            Backing::Owned(bytes) => Some(bytes),
            _ => None,
        }
    }

    /// Read exact bytes at `offset` into an existing slice without allocation.
    pub fn read_exact_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        let end = offset
            .checked_add(buf.len() as u64)
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "offset overflow"))?;
        if end > self.len() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "read past end of media source",
            ));
        }
        match &mut self.backing {
            Backing::Shared(bytes) => {
                let start = offset as usize;
                buf.copy_from_slice(&bytes[start..start + buf.len()]);
                Ok(())
            }
            Backing::Owned(bytes) => {
                let start = offset as usize;
                buf.copy_from_slice(&bytes[start..start + buf.len()]);
                Ok(())
            }
            #[cfg(unix)]
            Backing::File { file, .. } => {
                use std::os::unix::fs::FileExt;
                file.read_exact_at(buf, offset)
            }
            Backing::Reader { reader, pos, .. } => {
                if *pos != offset {
                    reader.seek(SeekFrom::Start(offset))?;
                    *pos = offset;
                }
                reader.read_exact(buf)?;
                *pos += buf.len() as u64;
                Ok(())
            }
        }
    }

    /// Read up to `max_len` bytes at `offset` into `buf`, returning bytes read.
    pub fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        let total = self.len();
        if offset >= total || buf.is_empty() {
            return Ok(0);
        }
        let avail = (total - offset).min(buf.len() as u64) as usize;
        self.read_exact_at(offset, &mut buf[..avail])?;
        Ok(avail)
    }

    /// Borrow a slice of `len` bytes starting at `offset` (zero-copy when in memory,
    /// scratch-reusing when file/reader-backed).
    #[inline]
    pub fn slice_at(&mut self, offset: u64, len: usize) -> io::Result<&[u8]> {
        let end = offset
            .checked_add(len as u64)
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "offset overflow"))?;
        if end > self.len() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "slice past end of media source",
            ));
        }
        match &mut self.backing {
            Backing::Shared(bytes) => {
                let start = offset as usize;
                Ok(&bytes[start..start + len])
            }
            Backing::Owned(bytes) => {
                let start = offset as usize;
                Ok(&bytes[start..start + len])
            }
            #[cfg(unix)]
            Backing::File { file, .. } => {
                use std::os::unix::fs::FileExt;
                self.scratch.resize(len, 0);
                file.read_exact_at(&mut self.scratch[..len], offset)?;
                Ok(&self.scratch[..len])
            }
            Backing::Reader { reader, pos, .. } => {
                self.scratch.resize(len, 0);
                if *pos != offset {
                    reader.seek(SeekFrom::Start(offset))?;
                    *pos = offset;
                }
                reader.read_exact(&mut self.scratch[..len])?;
                *pos += len as u64;
                Ok(&self.scratch[..len])
            }
        }
    }
}
