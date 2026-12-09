//! Convert Android decoder allocations that Vulkan cannot sample through EGLImage.
use glow::HasContext;
use ndk::{
    hardware_buffer::{HardwareBuffer, HardwareBufferDesc, HardwareBufferRef, HardwareBufferUsage},
    hardware_buffer_format::HardwareBufferFormat,
};
use std::{
    ffi::{c_char, c_void},
    os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd},
    ptr::{null, null_mut},
};

type Handle = *mut c_void;
const EGL_NONE: i32 = 0x3038;
const EGL_NATIVE_BUFFER_ANDROID: u32 = 0x3140;
const EGL_IMAGE_PRESERVED_KHR: i32 = 0x30d2;
const EGL_SYNC_NATIVE_FENCE_ANDROID: u32 = 0x3144;
const EGL_SYNC_NATIVE_FENCE_FD_ANDROID: i32 = 0x3145;
const TEXTURE_EXTERNAL: u32 = 0x8d65;

#[link(name = "EGL")]
unsafe extern "C" {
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

type CreateFence = unsafe extern "C" fn(Handle, u32, *const i32) -> Handle;
type DestroyFence = unsafe extern "C" fn(Handle, Handle) -> u32;
type WaitFence = unsafe extern "C" fn(Handle, Handle, i32) -> u32;
type ExportFence = unsafe extern "C" fn(Handle, Handle) -> i32;
type BindImage = unsafe extern "C" fn(u32, Handle);

macro_rules! entry {
    ($symbol:expr, $ty:ty) => {{
        let entry = eglGetProcAddress($symbol.as_ptr());
        if entry.is_null() {
            return Err(format!(
                "Android graphics driver lacks {}",
                $symbol.to_string_lossy()
            ));
        }
        std::mem::transmute::<*const c_void, $ty>(entry)
    }};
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

struct Context {
    display: Handle,
    context: Handle,
    surface: Handle,
}

impl Context {
    fn new() -> Result<Self, String> {
        unsafe {
            let display = eglGetDisplay(null_mut());
            check(!display.is_null(), "Get Android EGL display")?;
            check(
                eglInitialize(display, null_mut(), null_mut()) != 0,
                "Initialize Android EGL display",
            )?;
            const EGL_SURFACE_TYPE: i32 = 0x3033;
            const EGL_PBUFFER_BIT: i32 = 1;
            const EGL_RENDERABLE_TYPE: i32 = 0x3040;
            const EGL_OPENGL_ES2_BIT: i32 = 4;
            const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;
            const EGL_WIDTH: i32 = 0x3057;
            const EGL_HEIGHT: i32 = 0x3056;
            let mut config = null_mut();
            let mut count = 0;
            let attributes = [
                EGL_SURFACE_TYPE,
                EGL_PBUFFER_BIT,
                EGL_RENDERABLE_TYPE,
                EGL_OPENGL_ES2_BIT,
                EGL_NONE,
            ];
            check(
                eglChooseConfig(display, attributes.as_ptr(), &mut config, 1, &mut count) != 0
                    && count == 1,
                "Choose an offscreen Android EGL configuration",
            )?;
            let mut egl = Self {
                display,
                context: null_mut(),
                surface: null_mut(),
            };
            egl.context = eglCreateContext(
                display,
                config,
                null_mut(),
                [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE].as_ptr(),
            );
            check(
                !egl.context.is_null(),
                "Create Android EGL conversion context",
            )?;
            egl.surface = eglCreatePbufferSurface(
                display,
                config,
                [EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE].as_ptr(),
            );
            check(
                !egl.surface.is_null(),
                "Create offscreen Android EGL surface",
            )?;
            check(
                eglMakeCurrent(display, egl.surface, egl.surface, egl.context) != 0,
                "Activate Android EGL conversion context",
            )?;
            Ok(egl)
        }
    }

    fn image(&self, buffer: &HardwareBuffer) -> Result<Image, String> {
        unsafe {
            let client = eglGetNativeClientBufferANDROID(buffer.as_ptr().cast());
            check(!client.is_null(), "Get decoder EGL client buffer")?;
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
}

impl Drop for Context {
    fn drop(&mut self) {
        unsafe {
            eglMakeCurrent(self.display, null_mut(), null_mut(), null_mut());
            if !self.surface.is_null() {
                eglDestroySurface(self.display, self.surface);
            }
            if !self.context.is_null() {
                eglDestroyContext(self.display, self.context);
            }
        }
    }
}

struct Image {
    display: Handle,
    handle: Handle,
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe { eglDestroyImageKHR(self.display, self.handle) };
    }
}

pub(super) struct Converter {
    gl: glow::Context,
    input: glow::NativeTexture,
    output: glow::NativeTexture,
    framebuffer: glow::NativeFramebuffer,
    crop: Option<glow::NativeUniformLocation>,
    bind_image: BindImage,
    create_fence: CreateFence,
    destroy_fence: DestroyFence,
    wait_fence: WaitFence,
    export_fence: ExportFence,
    egl: Context,
}

impl Converter {
    pub(super) fn new() -> Result<Self, String> {
        let egl = Context::new()?;
        unsafe {
            let bind_image = entry!(c"glEGLImageTargetTexture2DOES", BindImage);
            let create_fence = entry!(c"eglCreateSyncKHR", CreateFence);
            let destroy_fence = entry!(c"eglDestroySyncKHR", DestroyFence);
            let wait_fence = entry!(c"eglWaitSyncKHR", WaitFence);
            let export_fence = entry!(c"eglDupNativeFenceFDANDROID", ExportFence);
            let gl =
                glow::Context::from_loader_function_cstr(|name| eglGetProcAddress(name.as_ptr()));
            let program = gl.create_program()?;
            for (stage, source) in [
                (
                    glow::VERTEX_SHADER,
                    "attribute vec2 position; uniform vec4 crop; varying highp vec2 uv; void main() { uv = crop.xy + (position * 0.5 + 0.5) * crop.zw; gl_Position = vec4(position, 0.0, 1.0); }",
                ),
                (
                    glow::FRAGMENT_SHADER,
                    "#extension GL_OES_EGL_image_external : require\nprecision highp float; uniform samplerExternalOES frame; varying highp vec2 uv; void main() { gl_FragColor = texture2D(frame, uv); }",
                ),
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
            let input = gl.create_texture()?;
            gl.bind_texture(TEXTURE_EXTERNAL, Some(input));
            for (parameter, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
                (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(TEXTURE_EXTERNAL, parameter, value as i32);
            }
            gl.disable(glow::DITHER);
            let output = gl.create_texture()?;
            let framebuffer = gl.create_framebuffer()?;
            Ok(Self {
                gl,
                input,
                output,
                framebuffer,
                crop,
                bind_image,
                create_fence,
                destroy_fence,
                wait_fence,
                export_fence,
                egl,
            })
        }
    }

    pub(super) fn convert(
        &mut self,
        source: &HardwareBuffer,
        size: (u32, u32),
        [left, top, right, bottom]: [i32; 4],
        ready: Option<OwnedFd>,
    ) -> Result<(HardwareBufferRef, OwnedFd), String> {
        let target = HardwareBuffer::allocate(HardwareBufferDesc {
            width: size.0,
            height: size.1,
            layers: 1,
            format: HardwareBufferFormat::R8G8B8A8_UNORM,
            usage: HardwareBufferUsage::GPU_COLOR_OUTPUT | HardwareBufferUsage::GPU_SAMPLED_IMAGE,
            stride: 0,
        })
        .map_err(|e| format!("Allocate EGL video conversion output: {e}"))?;
        let source_image = self.egl.image(source)?;
        let target_image = self.egl.image(&target)?;
        let dimensions = source.describe();
        let (width, height) = (dimensions.width as f32, dimensions.height as f32);
        unsafe {
            let display = self.egl.display;
            if let Some(ready) = ready {
                let attributes = [
                    EGL_SYNC_NATIVE_FENCE_FD_ANDROID,
                    ready.as_raw_fd(),
                    EGL_NONE,
                ];
                let fence = (self.create_fence)(
                    display,
                    EGL_SYNC_NATIVE_FENCE_ANDROID,
                    attributes.as_ptr(),
                );
                check(!fence.is_null(), "Import decoder acquire fence into EGL")?;
                let _ = ready.into_raw_fd();
                let waiting = (self.wait_fence)(display, fence, 0) != 0;
                (self.destroy_fence)(display, fence);
                check(waiting, "Queue decoder acquire fence on EGL")?;
            }
            self.gl.bind_texture(TEXTURE_EXTERNAL, Some(self.input));
            (self.bind_image)(TEXTURE_EXTERNAL, source_image.handle);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.output));
            (self.bind_image)(glow::TEXTURE_2D, target_image.handle);
            self.gl
                .bind_framebuffer(glow::FRAMEBUFFER, Some(self.framebuffer));
            self.gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(self.output),
                0,
            );
            if self.gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return Err("EGL video conversion framebuffer is incomplete".into());
            }
            self.gl.viewport(0, 0, size.0 as i32, size.1 as i32);
            self.gl.uniform_4_f32(
                self.crop.as_ref(),
                left as f32 / width,
                top as f32 / height,
                (right - left) as f32 / width,
                (bottom - top) as f32 / height,
            );
            self.gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            let result = self.export_ready();
            let error = self.gl.get_error();
            if result.is_err() || error != glow::NO_ERROR {
                self.gl.finish();
            }
            if error != glow::NO_ERROR {
                return Err(format!(
                    "Sample MediaCodec surface in EGL: GL error {error:#x}"
                ));
            }
            Ok((target, result?))
        }
    }

    unsafe fn export_ready(&self) -> Result<OwnedFd, String> {
        let display = self.egl.display;
        unsafe {
            let fence = (self.create_fence)(display, EGL_SYNC_NATIVE_FENCE_ANDROID, null());
            check(!fence.is_null(), "Create EGL conversion completion fence")?;
            self.gl.flush();
            let fd = (self.export_fence)(display, fence);
            (self.destroy_fence)(display, fence);
            check(fd >= 0, "Export EGL conversion completion fence")?;
            Ok(OwnedFd::from_raw_fd(fd))
        }
    }

    pub(super) fn finish(&self) {
        unsafe { self.gl.finish() };
    }
}
