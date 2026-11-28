use objc2_app_kit::NSWindow;
use shrimply_launcher_ffi::macos::{Creation, Request};
use std::ffi::{c_char, c_void};

type Submit = unsafe extern "C" fn(*mut c_void, *const c_char, i32, i32, i32, i32) -> *const c_char;

unsafe extern "C" {
    fn shrimply_show_project_creation(
        parent: *const NSWindow,
        document: *const c_char,
        context: *mut c_void,
        submit: Submit,
    );
}

pub fn show(parent: &NSWindow) -> Option<Request> {
    let mut creation = Creation::new(shrimply_cross_ui_core::launcher::project_servers());
    let document = creation.document();
    // The native modal owns its front-end state and borrows this session until it closes.
    unsafe {
        shrimply_show_project_creation(
            parent,
            document.as_ptr(),
            std::ptr::from_mut(&mut creation).cast(),
            Creation::submit,
        );
    }
    creation.finish()
}
