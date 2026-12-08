//! Sample a capture hardware buffer into a recordable MediaCodec window.
use std::ffi::{c_char, c_void};
use std::ptr::{NonNull, null, null_mut};

use glow::HasContext;
use shrimply_visual_frame::android::AndroidImage;

const EGL_NONE: i32 = 0x3038;
const EGL_WINDOW_BIT: i32 = 0x0004;
const EGL_OPENGL_ES2_BIT: i32 = 0x0004;
const EGL_SURFACE_TYPE: i32 = 0x3033;
const EGL_RENDERABLE_TYPE: i32 = 0x3040;
const EGL_RED_SIZE: i32 = 0x3024;
const EGL_GREEN_SIZE: i32 = 0x3023;
const EGL_BLUE_SIZE: i32 = 0x3022;
const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;
const EGL_NATIVE_BUFFER_ANDROID: u32 = 0x3140;
const EGL_RECORDABLE_ANDROID: i32 = 0x3142;
const EGL_IMAGE_PRESERVED_KHR: i32 = 0x30d2;
const GL_TEXTURE_EXTERNAL_OES: u32 = 0x8d65;

type EglHandle = *mut c_void;

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetDisplay(native_display: EglHandle) -> EglHandle;
    fn eglInitialize(display: EglHandle, major: *mut i32, minor: *mut i32) -> u32;
    fn eglChooseConfig(
        display: EglHandle,
        attributes: *const i32,
        config: *mut EglHandle,
        capacity: i32,
        count: *mut i32,
    ) -> u32;
    fn eglCreateContext(
        display: EglHandle,
        config: EglHandle,
        shared: EglHandle,
        attributes: *const i32,
    ) -> EglHandle;
    fn eglCreateWindowSurface(
        display: EglHandle,
        config: EglHandle,
        window: EglHandle,
        attributes: *const i32,
    ) -> EglHandle;
    fn eglMakeCurrent(
        display: EglHandle,
        draw: EglHandle,
        read: EglHandle,
        context: EglHandle,
    ) -> u32;
    fn eglGetProcAddress(name: *const c_char) -> *const c_void;
    fn eglGetNativeClientBufferANDROID(buffer: *const c_void) -> EglHandle;
    fn eglCreateImageKHR(
        display: EglHandle,
        context: EglHandle,
        target: u32,
        buffer: EglHandle,
        attributes: *const i32,
    ) -> EglHandle;
    fn eglDestroyImageKHR(display: EglHandle, image: EglHandle) -> u32;
    fn eglPresentationTimeANDROID(display: EglHandle, surface: EglHandle, timestamp: i64) -> u32;
    fn eglSwapBuffers(display: EglHandle, surface: EglHandle) -> u32;
    fn eglDestroySurface(display: EglHandle, surface: EglHandle) -> u32;
    fn eglDestroyContext(display: EglHandle, context: EglHandle) -> u32;
    fn eglTerminate(display: EglHandle) -> u32;
    fn eglReleaseThread() -> u32;
    fn eglGetError() -> i32;
}

const VERTEX: &str = r#"
attribute vec2 position;
uniform vec4 crop;
uniform int turns;
uniform vec3 pack;
varying highp vec2 uv;
void main() {
    vec2 p = vec2(position.x * 0.5 + 0.5, 0.5 - position.y * 0.5);
    if (pack.x > 0.0) p = vec2(p.x * pack.x, 1.0 - p.y);
    if (turns == 1) p = vec2(p.y, 1.0 - p.x);
    if (turns == 2) p = vec2(1.0) - p;
    if (turns == 3) p = vec2(1.0 - p.y, p.x);
    uv = crop.xy + p * crop.zw;
    gl_Position = vec4(position, 0.0, 1.0);
}
"#;

const FRAGMENT: &str = r#"
#extension GL_OES_EGL_image_external : require
precision mediump float;
uniform samplerExternalOES frame;
uniform highp vec3 pack;
varying highp vec2 uv;
void main() {
    if (pack.x == 0.0) {
        gl_FragColor = texture2D(frame, uv);
    } else {
        highp vec2 step = pack.yz;
        gl_FragColor = vec4(texture2D(frame, uv - 1.5 * step).a,
                            texture2D(frame, uv - 0.5 * step).a,
                            texture2D(frame, uv + 0.5 * step).a,
                            texture2D(frame, uv + 1.5 * step).a);
    }
}
"#;

fn check_egl(result: bool, operation: &str) -> Result<(), String> {
    if result {
        Ok(())
    } else {
        Err(format!("{operation} (EGL {:#x})", unsafe { eglGetError() }))
    }
}

struct Egl {
    display: EglHandle,
    context: EglHandle,
    surface: EglHandle,
}

impl Egl {
    unsafe fn new(window: NonNull<c_void>) -> Result<Self, String> {
        let attributes = [
            EGL_SURFACE_TYPE,
            EGL_WINDOW_BIT,
            EGL_RENDERABLE_TYPE,
            EGL_OPENGL_ES2_BIT,
            EGL_RED_SIZE,
            8,
            EGL_GREEN_SIZE,
            8,
            EGL_BLUE_SIZE,
            8,
            EGL_RECORDABLE_ANDROID,
            1,
            EGL_NONE,
        ];
        unsafe {
            let display = eglGetDisplay(null_mut());
            check_egl(
                !display.is_null() && eglInitialize(display, null_mut(), null_mut()) != 0,
                "Initialize encoder EGL display",
            )?;
            let mut egl = Self {
                display,
                context: null_mut(),
                surface: null_mut(),
            };
            let mut config = null_mut();
            let mut count = 0;
            check_egl(
                eglChooseConfig(display, attributes.as_ptr(), &mut config, 1, &mut count) != 0
                    && count > 0,
                "Choose a recordable EGL configuration",
            )?;
            egl.context = eglCreateContext(
                display,
                config,
                null_mut(),
                [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE].as_ptr(),
            );
            check_egl(!egl.context.is_null(), "Create encoder EGL context")?;
            egl.surface = eglCreateWindowSurface(display, config, window.as_ptr(), null());
            check_egl(!egl.surface.is_null(), "Create encoder EGL window surface")?;
            check_egl(
                eglMakeCurrent(display, egl.surface, egl.surface, egl.context) != 0,
                "Bind encoder EGL context",
            )?;
            Ok(egl)
        }
    }
}

impl Drop for Egl {
    fn drop(&mut self) {
        unsafe {
            eglMakeCurrent(self.display, null_mut(), null_mut(), null_mut());
            if !self.surface.is_null() {
                eglDestroySurface(self.display, self.surface);
            }
            if !self.context.is_null() {
                eglDestroyContext(self.display, self.context);
            }
            eglTerminate(self.display);
            eglReleaseThread();
        }
    }
}

pub(super) struct EncoderSurface {
    gl: glow::Context,
    crop: Option<glow::NativeUniformLocation>,
    turns: Option<glow::NativeUniformLocation>,
    pack: Option<glow::NativeUniformLocation>,
    size: (i32, i32),
    alpha: Option<(glow::NativeFramebuffer, Vec<u8>)>,
    bind_image: unsafe extern "C" fn(u32, EglHandle),
    egl: Egl,
}

impl EncoderSurface {
    /// The window must be a live MediaCodec ANativeWindow when EGL attaches to it.
    pub(super) unsafe fn new(
        window: NonNull<c_void>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        unsafe {
            let egl = Egl::new(window)?;
            let bind_image = eglGetProcAddress(c"glEGLImageTargetTexture2DOES".as_ptr());
            if bind_image.is_null() {
                return Err("OpenGL ES cannot import the capture EGL image".into());
            }
            let bind_image = std::mem::transmute::<
                *const c_void,
                unsafe extern "C" fn(u32, EglHandle),
            >(bind_image);
            let gl =
                glow::Context::from_loader_function_cstr(|name| eglGetProcAddress(name.as_ptr()));
            let program = gl.create_program()?;
            for (kind, source) in [
                (glow::VERTEX_SHADER, VERTEX),
                (glow::FRAGMENT_SHADER, FRAGMENT),
            ] {
                let shader = gl.create_shader(kind)?;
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
            let turns = gl.get_uniform_location(program, "turns");
            let pack = gl.get_uniform_location(program, "pack");
            let vertices = [-1.0_f32, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
            let bytes: Vec<_> = vertices.into_iter().flat_map(f32::to_ne_bytes).collect();
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(gl.create_buffer()?));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes, glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
            gl.bind_texture(GL_TEXTURE_EXTERNAL_OES, Some(gl.create_texture()?));
            for (parameter, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(GL_TEXTURE_EXTERNAL_OES, parameter, value as i32);
            }
            gl.disable(glow::DITHER);
            gl.viewport(0, 0, width as i32, height as i32);
            Ok(Self {
                gl,
                crop,
                turns,
                pack,
                size: (width as i32, height as i32),
                alpha: None,
                bind_image,
                egl,
            })
        }
    }

    pub(super) fn present(
        &mut self,
        frame: &AndroidImage,
        rotation: i32,
        timestamp: i64,
    ) -> Result<&[u8], String> {
        let description = frame.buffer().describe();
        let width = description.width as f32;
        let height = description.height as f32;
        let [left, top, right, bottom] = frame.crop_rect()?.map(|coordinate| coordinate as f32);
        let crop_width = (right - left) / width;
        let crop_height = (bottom - top) / height;
        let turns = rotation.rem_euclid(360) / 90;
        unsafe {
            let buffer = eglGetNativeClientBufferANDROID(frame.buffer().as_ptr().cast());
            check_egl(!buffer.is_null(), "Get capture EGL client buffer")?;
            let image = eglCreateImageKHR(
                self.egl.display,
                null_mut(),
                EGL_NATIVE_BUFFER_ANDROID,
                buffer,
                [EGL_IMAGE_PRESERVED_KHR, 1, EGL_NONE].as_ptr(),
            );
            check_egl(!image.is_null(), "Import capture EGL image")?;
            (self.bind_image)(GL_TEXTURE_EXTERNAL_OES, image);
            self.gl.uniform_4_f32(
                self.crop.as_ref(),
                left / width,
                top / height,
                crop_width,
                crop_height,
            );
            self.gl.uniform_1_i32(self.turns.as_ref(), turns);
            self.gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            let submitted = check_egl(
                eglPresentationTimeANDROID(self.egl.display, self.egl.surface, timestamp) != 0,
                "Timestamp encoder surface frame",
            )
            .and_then(|()| {
                check_egl(
                    eglSwapBuffers(self.egl.display, self.egl.surface) != 0,
                    "Submit encoder surface frame",
                )
            });
            let read_alpha = frame.has_alpha();
            // The codec can process the submitted color while GLES reads the mask.
            let alpha = if read_alpha && submitted.is_ok() {
                self.read_alpha(turns, crop_width, crop_height)
            } else {
                Ok(())
            };
            // A successful readback fences both draws. Keep the source image
            // acquired until the GPU finishes in the other cases too.
            if !read_alpha || submitted.is_err() || alpha.is_err() {
                self.gl.finish();
            }
            eglDestroyImageKHR(self.egl.display, image);
            let error = self.gl.get_error();
            if error != glow::NO_ERROR {
                return Err(format!("Draw capture into encoder surface (GL {error:#x})"));
            }
            submitted?;
            alpha?;
            if read_alpha {
                let (_, bytes) = self.alpha.as_ref().expect("live alpha framebuffer");
                Ok(&bytes[..self.size.0 as usize * self.size.1 as usize])
            } else {
                Ok(&[])
            }
        }
    }

    fn read_alpha(&mut self, turns: i32, crop_width: f32, crop_height: f32) -> Result<(), String> {
        let (width, height) = self.size;
        let packed_width = (width + 3) / 4;
        let stride = packed_width as usize * 4;
        let gl = &self.gl;
        unsafe {
            if self.alpha.is_none() {
                let framebuffer = gl.create_framebuffer()?;
                let texture = gl.create_texture()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA as i32,
                    packed_width,
                    height,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    Some(texture),
                    0,
                );
                if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                    gl.delete_framebuffer(framebuffer);
                    gl.delete_texture(texture);
                    return Err("Create live alpha readback framebuffer".into());
                }
                self.alpha = Some((framebuffer, vec![0; stride * height as usize]));
            }
            let (framebuffer, bytes) = self.alpha.as_mut().expect("live alpha framebuffer");
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(*framebuffer));
            gl.viewport(0, 0, packed_width, height);
            let (dx, dy) = match turns {
                1 => (0.0, -crop_height),
                2 => (-crop_width, 0.0),
                3 => (0.0, crop_height),
                _ => (crop_width, 0.0),
            };
            let w = width as f32;
            gl.uniform_3_f32(self.pack.as_ref(), stride as f32 / w, dx / w, dy / w);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            // Pack four alpha samples per texel, reading only one byte per output pixel.
            gl.read_pixels(
                0,
                0,
                packed_width,
                height,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(bytes)),
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(0, 0, width, height);
            gl.uniform_3_f32(self.pack.as_ref(), 0.0, 0.0, 0.0);
            let error = gl.get_error();
            if error != glow::NO_ERROR {
                return Err(format!("Read live alpha framebuffer (GL {error:#x})"));
            }
            let width = width as usize;
            if width != stride {
                for row in 1..height as usize {
                    let start = row * stride;
                    bytes.copy_within(start..start + width, row * width);
                }
            }
            Ok(())
        }
    }
}
