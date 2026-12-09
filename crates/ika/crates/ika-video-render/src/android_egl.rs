//! EGL setup and Android hardware-buffer sampling shared by playback and recording.
use glow::HasContext;
use ndk::hardware_buffer::HardwareBuffer;
use std::{
    ffi::{CStr, c_char, c_void},
    ptr::{NonNull, null, null_mut},
};

mod converter;
pub(crate) use converter::Converter;
pub const TEXTURE_EXTERNAL: u32 = 0x8d65;

type Handle = *mut c_void;
type BindImage = unsafe extern "C" fn(u32, Handle);
pub(super) const EGL_NONE: i32 = 0x3038;
const EGL_NATIVE_BUFFER_ANDROID: u32 = 0x3140;
const EGL_IMAGE_PRESERVED_KHR: i32 = 0x30d2;

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetCurrentContext() -> Handle;
    fn eglGetDisplay(display: Handle) -> Handle;
    fn eglInitialize(display: Handle, major: *mut i32, minor: *mut i32) -> u32;
    fn eglChooseConfig(
        display: Handle,
        attributes: *const i32,
        config: *mut Handle,
        count: i32,
        matched: *mut i32,
    ) -> u32;
    fn eglCreateContext(
        display: Handle,
        config: Handle,
        share: Handle,
        attributes: *const i32,
    ) -> Handle;
    fn eglCreateWindowSurface(
        display: Handle,
        config: Handle,
        window: Handle,
        attributes: *const i32,
    ) -> Handle;
    fn eglPresentationTimeANDROID(display: Handle, surface: Handle, timestamp: i64) -> u32;
    fn eglSwapBuffers(display: Handle, surface: Handle) -> u32;
    fn eglReleaseThread() -> u32;
    fn eglCreatePbufferSurface(display: Handle, config: Handle, attributes: *const i32) -> Handle;
    fn eglMakeCurrent(display: Handle, draw: Handle, read: Handle, context: Handle) -> u32;
    fn eglGetNativeClientBufferANDROID(buffer: Handle) -> Handle;
    fn eglGetProcAddress(name: *const c_char) -> *const c_void;
    fn eglCreateImageKHR(
        display: Handle,
        context: Handle,
        target: u32,
        buffer: Handle,
        attributes: *const i32,
    ) -> Handle;
    fn eglDestroyImageKHR(display: Handle, image: Handle) -> u32;
    fn eglDestroySurface(display: Handle, surface: Handle) -> u32;
    fn eglDestroyContext(display: Handle, context: Handle) -> u32;
    fn eglGetError() -> i32;
}

fn check(success: bool, operation: &str) -> Result<(), String> {
    if success {
        Ok(())
    } else {
        Err(format!("{operation}: EGL error {:#x}", unsafe {
            eglGetError()
        }))
    }
}

pub struct Context {
    display: Handle,
    context: Handle,
    surface: Handle,
    bind_image: BindImage,
}

impl Context {
    /// Attach a recordable surface to a live MediaCodec native window.
    ///
    /// # Safety
    /// The caller must retain the native window through the lifetime of this context.
    pub unsafe fn for_window(window: NonNull<c_void>) -> Result<Self, String> {
        unsafe { Self::new(Some(window)) }
    }

    unsafe fn new(window: Option<NonNull<c_void>>) -> Result<Self, String> {
        const EGL_SURFACE_TYPE: i32 = 0x3033;
        const EGL_WINDOW_BIT: i32 = 4;
        const EGL_PBUFFER_BIT: i32 = 1;
        const EGL_RENDERABLE_TYPE: i32 = 0x3040;
        const EGL_OPENGL_ES2_BIT: i32 = 4;
        const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;
        const EGL_WIDTH: i32 = 0x3057;
        const EGL_HEIGHT: i32 = 0x3056;
        const EGL_RED_SIZE: i32 = 0x3024;
        const EGL_GREEN_SIZE: i32 = 0x3023;
        const EGL_BLUE_SIZE: i32 = 0x3022;
        const EGL_RECORDABLE_ANDROID: i32 = 0x3142;
        let mut attributes = vec![
            EGL_SURFACE_TYPE,
            if window.is_some() {
                EGL_WINDOW_BIT
            } else {
                EGL_PBUFFER_BIT
            },
            EGL_RENDERABLE_TYPE,
            EGL_OPENGL_ES2_BIT,
        ];
        if window.is_some() {
            attributes.extend([
                EGL_RED_SIZE,
                8,
                EGL_GREEN_SIZE,
                8,
                EGL_BLUE_SIZE,
                8,
                EGL_RECORDABLE_ANDROID,
                1,
            ]);
        }
        attributes.push(EGL_NONE);
        unsafe {
            let display = eglGetDisplay(null_mut());
            check(
                !display.is_null() && eglInitialize(display, null_mut(), null_mut()) != 0,
                "Initialize the Android EGL display",
            )?;
            let mut config = null_mut();
            let mut count = 0;
            check(
                eglChooseConfig(display, attributes.as_ptr(), &mut config, 1, &mut count) != 0
                    && count > 0,
                "Choose an Android EGL configuration",
            )?;
            let bind = Self::entry(c"glEGLImageTargetTexture2DOES")?;
            let mut egl = Self {
                display,
                context: null_mut(),
                surface: null_mut(),
                bind_image: std::mem::transmute::<*const c_void, BindImage>(bind),
            };
            egl.context = eglCreateContext(
                display,
                config,
                null_mut(),
                [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE].as_ptr(),
            );
            check(!egl.context.is_null(), "Create Android EGL context")?;
            egl.surface = if let Some(window) = window {
                eglCreateWindowSurface(display, config, window.as_ptr(), null())
            } else {
                eglCreatePbufferSurface(
                    display,
                    config,
                    [EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE].as_ptr(),
                )
            };
            check(!egl.surface.is_null(), "Create Android EGL surface")?;
            egl.make_current()?;
            Ok(egl)
        }
    }

    fn entry(name: &CStr) -> Result<*const c_void, String> {
        let entry = unsafe { eglGetProcAddress(name.as_ptr()) };
        if entry.is_null() {
            return Err(format!(
                "Android graphics driver lacks {}",
                name.to_string_lossy()
            ));
        }
        Ok(entry)
    }

    pub fn make_current(&self) -> Result<(), String> {
        unsafe {
            check(
                eglGetCurrentContext() == self.context
                    || eglMakeCurrent(self.display, self.surface, self.surface, self.context) != 0,
                "Activate Android EGL context",
            )
        }
    }

    pub fn present(&self, timestamp: i64) -> Result<(), String> {
        unsafe {
            check(
                eglPresentationTimeANDROID(self.display, self.surface, timestamp) != 0,
                "Timestamp encoder surface frame",
            )?;
            check(
                eglSwapBuffers(self.display, self.surface) != 0,
                "Submit encoder surface frame",
            )
        }
    }

    pub fn image(&self, buffer: &HardwareBuffer) -> Result<Image, String> {
        unsafe {
            let client = eglGetNativeClientBufferANDROID(buffer.as_ptr().cast());
            check(!client.is_null(), "Get Android EGL client buffer")?;
            let handle = eglCreateImageKHR(
                self.display,
                null_mut(),
                EGL_NATIVE_BUFFER_ANDROID,
                client,
                [EGL_IMAGE_PRESERVED_KHR, 1, EGL_NONE].as_ptr(),
            );
            check(!handle.is_null(), "Import Android buffer into EGL")?;
            Ok(Image {
                display: self.display,
                handle,
            })
        }
    }

    /// # Safety
    /// The EGL context must be current and a texture of this target bound.
    pub unsafe fn bind_image(&self, target: u32, image: &Image) {
        unsafe { (self.bind_image)(target, image.handle) }
    }

    pub fn external_video(
        &self,
        vertex: &str,
        fragment: &str,
        filter: u32,
    ) -> Result<ExternalVideo, String> {
        self.make_current()?;
        unsafe {
            let gl =
                glow::Context::from_loader_function_cstr(|name| eglGetProcAddress(name.as_ptr()));
            let program = gl.create_program()?;
            for (stage, source) in [
                (glow::VERTEX_SHADER, vertex),
                (glow::FRAGMENT_SHADER, fragment),
            ] {
                let shader = gl.create_shader(stage)?;
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.bind_attrib_location(program, 0, "position");
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            gl.use_program(Some(program));
            let crop = gl.get_uniform_location(program, "crop");
            let vertices = [-1.0_f32, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
            let bytes = vertices.map(f32::to_ne_bytes);
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(gl.create_buffer()?));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes.as_flattened(), glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
            let texture = gl.create_texture()?;
            gl.bind_texture(TEXTURE_EXTERNAL, Some(texture));
            for (parameter, value) in [
                (glow::TEXTURE_MIN_FILTER, filter),
                (glow::TEXTURE_MAG_FILTER, filter),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(TEXTURE_EXTERNAL, parameter, value as i32);
            }
            gl.disable(glow::DITHER);
            Ok(ExternalVideo {
                gl,
                program,
                crop,
                texture,
            })
        }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        unsafe {
            let current = !self.context.is_null() && eglGetCurrentContext() == self.context;
            if current {
                eglMakeCurrent(self.display, null_mut(), null_mut(), null_mut());
            }
            if !self.surface.is_null() {
                eglDestroySurface(self.display, self.surface);
            }
            if !self.context.is_null() {
                eglDestroyContext(self.display, self.context);
            }
            if current {
                eglReleaseThread();
            }
            // The process-wide default display can still be used by the UI or
            // another codec worker.
        }
    }
}

pub struct Image {
    display: Handle,
    handle: Handle,
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe { eglDestroyImageKHR(self.display, self.handle) };
    }
}

pub struct ExternalVideo {
    pub gl: glow::Context,
    pub program: glow::NativeProgram,
    pub crop: Option<glow::NativeUniformLocation>,
    pub texture: glow::NativeTexture,
}
