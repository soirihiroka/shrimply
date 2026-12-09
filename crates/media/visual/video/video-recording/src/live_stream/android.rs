//! Sample a capture hardware buffer into a recordable MediaCodec window.
use std::{ffi::c_void, ptr::NonNull};

use glow::HasContext;
use ika_video_render::android_egl::{Context, TEXTURE_EXTERNAL};
use shrimply_visual_frame::android::AndroidImage;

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

pub(super) struct EncoderSurface {
    gl: glow::Context,
    crop: Option<glow::NativeUniformLocation>,
    turns: Option<glow::NativeUniformLocation>,
    pack: Option<glow::NativeUniformLocation>,
    size: (i32, i32),
    alpha: Option<(glow::NativeFramebuffer, Vec<u8>)>,
    egl: Context,
}

impl EncoderSurface {
    /// The window must be a live MediaCodec ANativeWindow when EGL attaches to it.
    pub(super) unsafe fn new(
        window: NonNull<c_void>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        unsafe {
            let egl = Context::for_window(window)?;
            let external = egl.external_video(VERTEX, FRAGMENT, glow::LINEAR)?;
            let gl = external.gl;
            let crop = external.crop;
            let turns = gl.get_uniform_location(external.program, "turns");
            let pack = gl.get_uniform_location(external.program, "pack");
            gl.viewport(0, 0, width as i32, height as i32);
            Ok(Self {
                gl,
                crop,
                turns,
                pack,
                size: (width as i32, height as i32),
                alpha: None,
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
            self.egl.make_current()?;
            let image = self.egl.image(frame.buffer())?;
            self.egl.bind_image(TEXTURE_EXTERNAL, &image);
            self.gl.uniform_4_f32(
                self.crop.as_ref(),
                left / width,
                top / height,
                crop_width,
                crop_height,
            );
            self.gl.uniform_1_i32(self.turns.as_ref(), turns);
            self.gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            let read_alpha = frame.has_alpha();
            let alpha = if read_alpha {
                self.read_alpha(turns, crop_width, crop_height)
            } else {
                Ok(())
            };
            // A successful readback fences both draws. Keep the source image
            // acquired until the GPU finishes in the other cases too.
            if !read_alpha || alpha.is_err() {
                self.gl.finish();
            }
            let error = self.gl.get_error();
            if error != glow::NO_ERROR {
                return Err(format!("Draw capture into encoder surface (GL {error:#x})"));
            }
            alpha?;
            self.egl.present(timestamp)?;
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
