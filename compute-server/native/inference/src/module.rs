//! Load the embedded PTX once per GPU architecture and cache the linked binary.
use anyhow::{Context, Result};
use cudarc::driver::sys::*;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    path::Path,
    ptr::null_mut,
};

struct LinkState(CUlinkState);

impl Drop for LinkState {
    fn drop(&mut self) {
        unsafe {
            cuLinkDestroy(self.0);
        }
    }
}

impl LinkState {
    fn new() -> Result<Self> {
        let mut state = null_mut();
        unsafe { cuLinkCreate_v2(0, null_mut(), null_mut(), &mut state).result()? };
        Ok(Self(state))
    }

    // The driver owns the image until cuLinkDestroy. Tie the returned slice
    // to the link state so it cannot outlive the driver allocation.
    fn compile(&mut self, ptx: &mut [u8]) -> Result<&[u8]> {
        unsafe {
            cuLinkAddData_v2(
                self.0,
                CUjitInputType::CU_JIT_INPUT_PTX,
                ptx.as_mut_ptr().cast(),
                ptx.len(),
                c"kernels".as_ptr(),
                0,
                null_mut(),
                null_mut(),
            )
            .result()
            .context("add kernel PTX")?;
            let (mut data, mut size) = (null_mut(), 0);
            cuLinkComplete(self.0, &mut data, &mut size)
                .result()
                .context("link CUDA kernels")?;
            Ok(std::slice::from_raw_parts(data.cast::<u8>(), size))
        }
    }
}

fn cached(path: &Path) -> Result<Option<CUmodule>> {
    let Ok(blob) = fs::read(path) else {
        return Ok(None);
    };
    let Some((checksum, bin)) = blob.split_at_checked(Sha256::output_size()) else {
        return Ok(None);
    };
    if bin.is_empty() || Sha256::digest(bin).as_slice() != checksum {
        return Ok(None);
    }
    let mut module = null_mut();
    match unsafe { cuModuleLoadData(&mut module, bin.as_ptr().cast()) } {
        CUresult::CUDA_ERROR_INVALID_IMAGE | CUresult::CUDA_ERROR_NO_BINARY_FOR_GPU => Ok(None),
        status => {
            status.result().context("load cached CUDA kernels")?;
            Ok(Some(module))
        }
    }
}

pub(super) fn load(dir: &Path, device: i32) -> Result<(CUmodule, i32)> {
    let mut ptx = include_bytes!(concat!(env!("OUT_DIR"), "/kernels.ptx")).to_vec();
    if ptx.last() != Some(&0) {
        ptx.push(0)
    }
    let attr = |key| -> Result<i32> {
        let mut n = 0;
        unsafe { cuDeviceGetAttribute(&mut n, key, device).result()? };
        Ok(n)
    };
    let sm = 10 * attr(CUdevice_attribute::CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MAJOR)?
        + attr(CUdevice_attribute::CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MINOR)?;
    let key = Sha256::digest(&ptx)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    fs::create_dir_all(dir)?;
    let path = dir.join(format!("sm{sm}-{key}.cubin"));
    let lock = File::create(dir.join("compile.lock"))?;
    lock.lock()?;
    if let Some(module) = cached(&path)? {
        return Ok((module, sm));
    }

    let mut linker = LinkState::new()?;
    let bin = linker.compile(&mut ptx)?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, [&Sha256::digest(bin)[..], bin].concat())?;
    fs::rename(tmp, path)?;
    let mut module = null_mut();
    unsafe {
        cuModuleLoadData(&mut module, bin.as_ptr().cast())
            .result()
            .context("load linked CUDA kernels")?
    };
    Ok((module, sm))
}
