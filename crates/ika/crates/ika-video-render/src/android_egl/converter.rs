//! Convert a decoder surface that Vulkan cannot sample without moving its pixels to the CPU.
use super::{Context, EGL_NONE, ExternalVideo, Handle, Image, TEXTURE_EXTERNAL, check};
use glow::HasContext;
use ndk::{
    hardware_buffer::{HardwareBuffer, HardwareBufferDesc, HardwareBufferRef, HardwareBufferUsage},
    hardware_buffer_format::HardwareBufferFormat,
};
use std::{
    ffi::c_void,
    os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd},
    ptr::null,
};

const EGL_SYNC_NATIVE_FENCE_ANDROID: u32 = 0x3144;
const EGL_SYNC_NATIVE_FENCE_FD_ANDROID: i32 = 0x3145;

type CreateFence = unsafe extern "C" fn(Handle, u32, *const i32) -> Handle;
type DestroyFence = unsafe extern "C" fn(Handle, Handle) -> u32;
type WaitFence = unsafe extern "C" fn(Handle, Handle, i32) -> u32;
type ExportFence = unsafe extern "C" fn(Handle, Handle) -> i32;

const VERTEX: &str = r#"
attribute vec2 position;
uniform vec4 crop;
varying highp vec2 uv;
void main() {
    uv = crop.xy + (position * 0.5 + 0.5) * crop.zw;
    gl_Position = vec4(position, 0.0, 1.0);
}
"#;

const FRAGMENT: &str = r#"
#extension GL_OES_EGL_image_external : require
precision highp float;
uniform samplerExternalOES frame;
varying highp vec2 uv;
void main() { gl_FragColor = texture2D(frame, uv); }
"#;

struct Target {
    size: (u32, u32),
    image: Image,
    buffer: HardwareBufferRef,
    returned: Option<OwnedFd>,
}

pub(crate) struct Converter {
    targets: [Option<Target>; 2],
    next: usize,
    video: ExternalVideo,
    output: glow::NativeTexture,
    framebuffer: glow::NativeFramebuffer,
    create_fence: CreateFence,
    destroy_fence: DestroyFence,
    wait_fence: WaitFence,
    export_fence: ExportFence,
    egl: Context,
}

impl Converter {
    pub(crate) fn new() -> Result<Self, String> {
        let egl = unsafe { Context::new(None)? };
        let video = egl.external_video(VERTEX, FRAGMENT, glow::NEAREST)?;
        unsafe {
            Ok(Self {
                targets: [None, None],
                next: 0,
                output: video.gl.create_texture()?,
                framebuffer: video.gl.create_framebuffer()?,
                video,
                create_fence: std::mem::transmute::<*const c_void, CreateFence>(Context::entry(
                    c"eglCreateSyncKHR",
                )?),
                destroy_fence: std::mem::transmute::<*const c_void, DestroyFence>(Context::entry(
                    c"eglDestroySyncKHR",
                )?),
                wait_fence: std::mem::transmute::<*const c_void, WaitFence>(Context::entry(
                    c"eglWaitSyncKHR",
                )?),
                export_fence: std::mem::transmute::<*const c_void, ExportFence>(Context::entry(
                    c"eglDupNativeFenceFDANDROID",
                )?),
                egl,
            })
        }
    }

    pub(crate) fn convert(
        &mut self,
        source: &HardwareBuffer,
        size: (u32, u32),
        [left, top, right, bottom]: [i32; 4],
        ready: Option<OwnedFd>,
    ) -> Result<(usize, HardwareBufferRef, OwnedFd), String> {
        self.egl.make_current()?;
        let slot = self.next;
        self.next = (self.next + 1) % self.targets.len();
        if self.targets[slot]
            .as_ref()
            .is_none_or(|target| target.size != size)
        {
            let buffer = HardwareBuffer::allocate(HardwareBufferDesc {
                width: size.0,
                height: size.1,
                layers: 1,
                format: HardwareBufferFormat::R8G8B8A8_UNORM,
                usage: HardwareBufferUsage::GPU_COLOR_OUTPUT
                    | HardwareBufferUsage::GPU_SAMPLED_IMAGE,
                stride: 0,
            })
            .map_err(|error| format!("Allocate EGL conversion output: {error}"))?;
            let image = self.egl.image(&buffer)?;
            self.targets[slot] = Some(Target {
                size,
                image,
                buffer,
                returned: None,
            });
        }
        let source_image = self.egl.image(source)?;
        let dimensions = source.describe();
        let (width, height) = (dimensions.width as f32, dimensions.height as f32);
        let returned = self.targets[slot]
            .as_mut()
            .expect("EGL conversion target")
            .returned
            .take();
        if let Err(error) = self.queue_wait(returned) {
            self.targets[slot] = None;
            return Err(error);
        }
        self.queue_wait(ready)?;
        let target = self.targets[slot].as_ref().expect("EGL conversion target");
        let gl = &self.video.gl;
        unsafe {
            gl.bind_texture(TEXTURE_EXTERNAL, Some(self.video.texture));
            self.egl.bind_image(TEXTURE_EXTERNAL, &source_image);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.output));
            self.egl.bind_image(glow::TEXTURE_2D, &target.image);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(self.output),
                0,
            );
            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return Err("EGL video conversion framebuffer is incomplete".into());
            }
            gl.viewport(0, 0, size.0 as i32, size.1 as i32);
            gl.uniform_4_f32(
                self.video.crop.as_ref(),
                left as f32 / width,
                top as f32 / height,
                (right - left) as f32 / width,
                (bottom - top) as f32 / height,
            );
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            let result = self.export_ready();
            let error = gl.get_error();
            if result.is_err() || error != glow::NO_ERROR {
                gl.finish();
            }
            if error != glow::NO_ERROR {
                return Err(format!(
                    "Sample MediaCodec surface in EGL: GL error {error:#x}"
                ));
            }
            Ok((slot, target.buffer.clone(), result?))
        }
    }

    pub(crate) fn returned(&mut self, slot: usize, fence: Option<OwnedFd>) {
        self.targets[slot]
            .as_mut()
            .expect("EGL conversion target")
            .returned = fence;
    }

    fn queue_wait(&self, fence: Option<OwnedFd>) -> Result<(), String> {
        let Some(ready) = fence else {
            return Ok(());
        };
        let display = self.egl.display;
        let attributes = [
            EGL_SYNC_NATIVE_FENCE_FD_ANDROID,
            ready.as_raw_fd(),
            EGL_NONE,
        ];
        unsafe {
            let fence =
                (self.create_fence)(display, EGL_SYNC_NATIVE_FENCE_ANDROID, attributes.as_ptr());
            check(!fence.is_null(), "Import video acquire fence into EGL")?;
            let _ = ready.into_raw_fd();
            let waiting = (self.wait_fence)(display, fence, 0) != 0;
            (self.destroy_fence)(display, fence);
            check(waiting, "Queue the video acquire fence on EGL")
        }
    }

    unsafe fn export_ready(&self) -> Result<OwnedFd, String> {
        let display = self.egl.display;
        unsafe {
            let fence = (self.create_fence)(display, EGL_SYNC_NATIVE_FENCE_ANDROID, null());
            check(!fence.is_null(), "Create EGL conversion completion fence")?;
            self.video.gl.flush();
            let fd = (self.export_fence)(display, fence);
            (self.destroy_fence)(display, fence);
            check(fd >= 0, "Export EGL conversion completion fence")?;
            Ok(OwnedFd::from_raw_fd(fd))
        }
    }

    pub(crate) fn finish(&self) {
        unsafe { self.video.gl.finish() };
    }
}
