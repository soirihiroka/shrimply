use glow::HasContext;
use panko::Color;
use panko::IVec2;

use crate::gl_loader;
use crate::preferences::store::{PreviewDownsampleMethod, PreviewUpsampleMethod};
use ika_video_render::opengl::ImportedTexture;
use shrimply_preview_provider_nori::{PreviewCanvas, Rect};
use shrimply_preview_render_vulkan::worker::Frame;
use shrimply_surface_gl::CanvasPresenter;

#[derive(Clone, Copy)]
pub struct Appearance {
    pub content_rect: Rect,
    pub clip_rect: Rect,
    pub shadow_size_px: u32,
    pub background_color: Color,
    pub upsample_method: PreviewUpsampleMethod,
    pub downsample_method: PreviewDownsampleMethod,
}

pub struct VideoRenderer {
    gl: glow::Context,
    program: glow::NativeProgram,
    vao: glow::NativeVertexArray,
    imported: Option<ImportedTexture>,
    surface_size_uniform: Option<glow::NativeUniformLocation>,
    content_rect_uniform: Option<glow::NativeUniformLocation>,
    overlay_renderer: CanvasPresenter,
}

impl VideoRenderer {
    pub fn new() -> Result<Self, String> {
        let gl = gl_loader::context();
        unsafe {
            let program = create_program(&gl)?;
            let vao = gl.create_vertex_array()?;
            let surface_size_uniform = gl.get_uniform_location(program, "u_surface_size");
            let content_rect_uniform = gl.get_uniform_location(program, "u_content_rect");
            let rgba_texture_uniform = gl.get_uniform_location(program, "u_rgba_texture");
            gl.use_program(Some(program));
            gl.uniform_1_i32(rgba_texture_uniform.as_ref(), 0);
            gl.use_program(None);
            Ok(Self {
                gl,
                program,
                vao,
                imported: None,
                surface_size_uniform,
                content_rect_uniform,
                overlay_renderer: CanvasPresenter::default(),
            })
        }
    }

    pub fn render(
        &mut self,
        surface: IVec2,
        pixels_per_point: f32,
        frame: Option<&Frame>,
        appearance: Appearance,
        draw_overlay: impl FnOnce(&PreviewCanvas),
    ) -> Result<(), String> {
        let width = surface.x.max(1);
        let height = surface.y.max(1);
        let framebuffer = unsafe { self.gl.get_parameter_framebuffer(glow::FRAMEBUFFER_BINDING) };
        let size = [width as u32, height as u32];
        let background =
            shrimply_preview_interaction_nori::surface::overlay_canvas(size, pixels_per_point);
        shrimply_preview_interaction_nori::surface::draw_background(
            &background,
            shrimply_preview_interaction_nori::surface::BackgroundAppearance {
                content_rect: appearance.content_rect,
                clip_rect: appearance.clip_rect,
                background: appearance.background_color,
                shadow_size: appearance.shadow_size_px,
                pixel_scale: pixels_per_point,
            },
        );
        self.overlay_renderer
            .present(&background, Color::TRANSPARENT, false)?;
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, framebuffer);
            self.gl.disable(glow::SCISSOR_TEST);
            self.gl.disable(glow::STENCIL_TEST);
            self.gl.color_mask(true, true, true, true);
            self.gl.blend_equation(glow::FUNC_ADD);
            self.gl.bind_sampler(0, None);
            self.gl.viewport(0, 0, width, height);
            self.gl.disable(glow::DEPTH_TEST);
            self.gl.disable(glow::CULL_FACE);
            self.gl.use_program(Some(self.program));
            self.gl.bind_vertex_array(Some(self.vao));
            self.gl.uniform_2_f32(
                self.surface_size_uniform.as_ref(),
                width as f32,
                height as f32,
            );
            self.gl.uniform_4_f32(
                self.content_rect_uniform.as_ref(),
                appearance.content_rect.left() * pixels_per_point,
                appearance.content_rect.top() * pixels_per_point,
                appearance.content_rect.width() * pixels_per_point,
                appearance.content_rect.height() * pixels_per_point,
            );
            self.gl.active_texture(glow::TEXTURE0);
            if let Some(frame) = frame {
                self.import_frame(frame)?;
                if let Some(imported) = &self.imported {
                    self.gl
                        .bind_texture(glow::TEXTURE_2D, Some(imported.texture));
                    self.set_sampling(appearance.upsample_method, appearance.downsample_method);
                }
            }
            self.gl.enable(glow::BLEND);
            self.gl.blend_func_separate(
                glow::SRC_ALPHA,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
            );
            let clip = appearance.clip_rect;
            self.gl.enable(glow::SCISSOR_TEST);
            let left = (clip.min.x * pixels_per_point).ceil() as i32;
            let top = (clip.min.y * pixels_per_point).ceil() as i32;
            let right = (clip.max.x * pixels_per_point).floor() as i32;
            let bottom = (clip.max.y * pixels_per_point).floor() as i32;
            self.gl.scissor(
                left,
                height - bottom,
                (right - left).max(0),
                (bottom - top).max(0),
            );
            if frame.is_some() {
                self.gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            }
            self.gl.disable(glow::SCISSOR_TEST);
            self.gl.disable(glow::BLEND);
            self.gl.bind_vertex_array(None);

            self.gl.use_program(None);
        }
        let overlay =
            shrimply_preview_interaction_nori::surface::overlay_canvas(size, pixels_per_point);
        draw_overlay(&overlay);
        self.overlay_renderer
            .present(&overlay, Color::TRANSPARENT, true)
    }

    fn import_frame(&mut self, frame: &Frame) -> Result<(), String> {
        if self
            .imported
            .as_ref()
            .is_some_and(|imported| imported.source == frame.display)
        {
            return Ok(());
        }
        let imported = ImportedTexture::new(&self.gl, &frame.display, gl_loader::proc_address)?;
        if let Some(previous) = self.imported.replace(imported) {
            previous.destroy(&self.gl);
        }
        Ok(())
    }

    fn set_sampling(
        &mut self,
        upsample_method: PreviewUpsampleMethod,
        downsample_method: PreviewDownsampleMethod,
    ) {
        unsafe {
            self.gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                match upsample_method {
                    PreviewUpsampleMethod::Nearest => glow::NEAREST,
                    PreviewUpsampleMethod::Bilinear => glow::LINEAR,
                } as i32,
            );
            self.gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                match downsample_method {
                    PreviewDownsampleMethod::Nearest => glow::NEAREST,
                    PreviewDownsampleMethod::Bilinear => glow::LINEAR,
                    PreviewDownsampleMethod::Trilinear => glow::LINEAR_MIPMAP_LINEAR,
                } as i32,
            );
        }
    }

    pub fn destroy(&mut self) {
        self.overlay_renderer.destroy();
        if let Some(imported) = self.imported.take() {
            imported.destroy(&self.gl);
        }
        unsafe {
            self.gl.delete_vertex_array(self.vao);
            self.gl.delete_program(self.program);
        }
    }
}

fn create_program(gl: &glow::Context) -> Result<glow::NativeProgram, String> {
    unsafe {
        let vertex = compile_shader(gl, glow::VERTEX_SHADER, VIDEO_VERTEX_SHADER)?;
        let fragment = compile_shader(gl, glow::FRAGMENT_SHADER, VIDEO_FRAGMENT_SHADER)?;
        let program = gl.create_program()?;
        gl.attach_shader(program, vertex);
        gl.attach_shader(program, fragment);
        gl.link_program(program);
        let linked = gl.get_program_link_status(program);
        gl.detach_shader(program, vertex);
        gl.detach_shader(program, fragment);
        gl.delete_shader(vertex);
        gl.delete_shader(fragment);
        if !linked {
            let error = gl.get_program_info_log(program);
            gl.delete_program(program);
            return Err(error);
        }
        Ok(program)
    }
}

fn compile_shader(
    gl: &glow::Context,
    kind: u32,
    source: &str,
) -> Result<glow::NativeShader, String> {
    unsafe {
        let shader = gl.create_shader(kind)?;
        gl.shader_source(shader, source);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            let error = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            return Err(error);
        }
        Ok(shader)
    }
}

const VIDEO_VERTEX_SHADER: &str = include_str!("../shaders/video.vert.glsl");
const VIDEO_FRAGMENT_SHADER: &str = include_str!("../shaders/video.frag.glsl");
