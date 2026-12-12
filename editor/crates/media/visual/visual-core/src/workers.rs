use std::sync::RwLock;

// Cancellation stops future frames, but an in-flight frame can still own a
// mapped driver buffer. Hold a read lock for the lifetime of each renderer.
static EXITING: RwLock<bool> = RwLock::new(false);

pub(crate) fn begin_rendering() -> Result<impl Drop, String> {
    let guard = EXITING.read().expect("visual worker lock poisoned");
    if *guard {
        return Err("editor exiting".into());
    }
    Ok(guard)
}

/// Call at process exit after stopping previews. Wait for GPU resources to
/// drop, including cancelled jobs, without waiting on remote analysis requests.
pub fn shutdown_visual_workers() {
    crate::modifier_cache::cancel_all();
    crate::transparent_fill::analysis::cancel_all();
    crate::camera_reconstruction::cancel_all();
    crate::sam2::analysis::clear();
    *EXITING.write().expect("visual worker lock poisoned") = true;
}
