use glow::HasContext;
use ika::gpu::canvas::Canvas;
use panko::Color;

#[cfg(any(target_os = "linux", windows))]
use ika_video_render::{opengl::Presenter, preview::Composition};

#[derive(Default)]
pub struct CanvasPresenter {
    #[cfg(any(target_os = "linux", windows))]
    native: Option<(Box<Composition>, Presenter)>,
    resources: Option<Resources>,
}

struct Resources {
    gl: glow::Context,
    program: glow::NativeProgram,
    vao: glow::NativeVertexArray,
    texture: glow::NativeTexture,
    size: [u32; 2],
}

impl CanvasPresenter {
    pub fn present(&mut self, canvas: &Canvas, clear: Color) -> Result<(), String> {
        #[cfg(any(target_os = "linux", windows))]
        if self.resources.is_none() {
            let already_presented = self.native.is_some();
            match self.present_native(canvas, clear) {
                Ok(()) => return Ok(()),
                Err(error) if already_presented => return Err(error),
                Err(error) => {
                    if let Some((_, presenter)) = self.native.take() {
                        presenter.destroy();
                    }
                    tracing::warn!(%error, "Ika canvas is using the OpenGL compatibility upload");
                }
            }
        }
        self.upload(canvas.size(), &canvas.read_rgba(clear)?)
    }

    #[cfg(any(target_os = "linux", windows))]
    fn present_native(&mut self, canvas: &Canvas, clear: Color) -> Result<(), String> {
        use crate::gl_loader;
        if self.native.is_none() {
            let presenter = Presenter::new(gl_loader::context(), gl_loader::proc_address)?;
            let composition = match Composition::new().map(Box::new) {
                Ok(composition) => composition,
                Err(error) => {
                    presenter.destroy();
                    return Err(error);
                }
            };
            self.native = Some((composition, presenter));
        }
        let (composition, presenter) = self.native.as_mut().expect("initialized Ika GL surface");
        presenter.present(&composition.render_canvas(canvas, clear)?)
    }

    /// Present a finished RGBA frame into the toolkit's currently bound framebuffer.
    fn upload(&mut self, size: [u32; 2], pixels: &[u8]) -> Result<(), String> {
        let [width, height] = size;
        if size.contains(&0)
            || size.iter().any(|&side| i32::try_from(side).is_err())
            || (width as usize)
                .checked_mul(height as usize)
                .and_then(|count| count.checked_mul(4))
                != Some(pixels.len())
        {
            return Err("Invalid RGBA frame for presentation".into());
        }
        if self.resources.is_none() {
            self.resources = Some(Resources::new(crate::gl_loader::context())?);
        }
        let resources = self.resources.as_mut().expect("initialized GL canvas");
        resources.present(size, pixels);
        Ok(())
    }

    /// Release resources with their owning OpenGL context current.
    pub fn destroy(&mut self) {
        #[cfg(any(target_os = "linux", windows))]
        if let Some((_, presenter)) = self.native.take() {
            presenter.destroy();
        }
        if let Some(Resources {
            gl,
            program,
            vao,
            texture,
            ..
        }) = self.resources.take()
        {
            unsafe {
                gl.delete_texture(texture);
                gl.delete_vertex_array(vao);
                gl.delete_program(program);
            }
        }
    }
}

impl Resources {
    fn new(gl: glow::Context) -> Result<Self, String> {
        unsafe {
            let vertex = compile(&gl, glow::VERTEX_SHADER, VERTEX)?;
            let fragment = match compile(&gl, glow::FRAGMENT_SHADER, FRAGMENT) {
                Ok(fragment) => fragment,
                Err(error) => {
                    gl.delete_shader(vertex);
                    return Err(error);
                }
            };
            let program = gl.create_program();
            if let Ok(program) = program {
                gl.attach_shader(program, vertex);
                gl.attach_shader(program, fragment);
                gl.link_program(program);
                gl.detach_shader(program, vertex);
                gl.detach_shader(program, fragment);
            }
            gl.delete_shader(vertex);
            gl.delete_shader(fragment);
            let program = program?;
            if !gl.get_program_link_status(program) {
                let error = gl.get_program_info_log(program);
                gl.delete_program(program);
                return Err(error);
            }
            let vao = match gl.create_vertex_array() {
                Ok(vao) => vao,
                Err(error) => {
                    gl.delete_program(program);
                    return Err(error);
                }
            };
            let texture = match gl.create_texture() {
                Ok(texture) => texture,
                Err(error) => {
                    gl.delete_vertex_array(vao);
                    gl.delete_program(program);
                    return Err(error);
                }
            };
            Ok(Self {
                gl,
                program,
                vao,
                texture,
                size: [0; 2],
            })
        }
    }

    fn present(&mut self, size: [u32; 2], pixels: &[u8]) {
        let gl = &self.gl;
        let [width, height] = size.map(|value| value as i32);
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_sampler(0, None);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
            gl.pixel_store_i32(glow::UNPACK_SKIP_ROWS, 0);
            gl.pixel_store_i32(glow::UNPACK_SKIP_PIXELS, 0);
            if self.size != size {
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MIN_FILTER,
                    glow::NEAREST as i32,
                );
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MAG_FILTER,
                    glow::NEAREST as i32,
                );
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    width,
                    height,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(pixels)),
                );
                self.size = size;
            } else {
                gl.tex_sub_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    0,
                    0,
                    width,
                    height,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(pixels)),
                );
            }
            gl.viewport(0, 0, width, height);
            for capability in [
                glow::BLEND,
                glow::DEPTH_TEST,
                glow::CULL_FACE,
                glow::SCISSOR_TEST,
                glow::STENCIL_TEST,
            ] {
                gl.disable(capability);
            }
            gl.color_mask(true, true, true, true);
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.use_program(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }
}

unsafe fn compile(
    gl: &glow::Context,
    kind: u32,
    source: &str,
) -> Result<glow::NativeShader, String> {
    unsafe {
        let shader = gl.create_shader(kind)?;
        gl.shader_source(shader, source);
        gl.compile_shader(shader);
        if gl.get_shader_compile_status(shader) {
            Ok(shader)
        } else {
            let error = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            Err(error)
        }
    }
}

const VERTEX: &str = "#version 330 core
out vec2 uv;
void main() {
    vec2 vertex = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(vertex * 2.0 - 1.0, 0.0, 1.0);
    uv = vec2(vertex.x, 1.0 - vertex.y);
}";

const FRAGMENT: &str = "#version 330 core
uniform sampler2D frame;
in vec2 uv;
out vec4 color;
void main() { color = texture(frame, uv); }";
