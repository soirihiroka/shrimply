use glow::HasContext;
use ika::gpu::canvas::Canvas;
use panko::Color;

#[derive(Default)]
pub struct CanvasPresenter {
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
    /// Present into the toolkit's currently bound framebuffer.
    pub fn present(&mut self, canvas: &Canvas, clear: Color, overlay: bool) -> Result<(), String> {
        if overlay && clear == Color::TRANSPARENT && canvas.is_empty()? {
            return Ok(());
        }
        let size = canvas.size();
        if self.resources.is_none() {
            self.resources = Some(Resources::new(crate::gl_loader::context())?);
        }
        let resources = self.resources.as_mut().expect("initialized GL canvas");
        let capture = overlay && canvas.reads_backdrop();
        let pixels = if capture {
            canvas.read_rgba_with_backdrop(&resources.read_backdrop(size))?
        } else {
            canvas.read_rgba(clear)?
        };
        resources.present(size, &pixels, overlay && !capture);
        Ok(())
    }

    /// Release resources with their owning OpenGL context current.
    pub fn destroy(&mut self) {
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

    fn read_backdrop(&self, [width, height]: [u32; 2]) -> Vec<u8> {
        let gl = &self.gl;
        let row = width as usize * 4;
        let mut pixels = vec![0; row * height as usize];
        unsafe {
            let read = gl.get_parameter_framebuffer(glow::READ_FRAMEBUFFER_BINDING);
            let draw = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            let buffer = gl.get_parameter_buffer(glow::PIXEL_PACK_BUFFER_BINDING);
            let pack = [
                glow::PACK_ALIGNMENT,
                glow::PACK_ROW_LENGTH,
                glow::PACK_SKIP_ROWS,
                glow::PACK_SKIP_PIXELS,
            ];
            let previous = pack.map(|parameter| gl.get_parameter_i32(parameter));
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, draw);
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            for (parameter, value) in pack.into_iter().zip([1, 0, 0, 0]) {
                gl.pixel_store_i32(parameter, value);
            }
            gl.read_pixels(
                0,
                0,
                width as i32,
                height as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut pixels)),
            );
            for (parameter, value) in pack.into_iter().zip(previous) {
                gl.pixel_store_i32(parameter, value);
            }
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, buffer);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, read);
        }
        let (upper, lower) = pixels.split_at_mut((height as usize / 2) * row);
        for (a, b) in upper
            .chunks_exact_mut(row)
            .zip(lower.chunks_exact_mut(row).rev())
        {
            a.swap_with_slice(b);
        }
        pixels
    }

    fn present(&mut self, size: [u32; 2], pixels: &[u8], overlay: bool) {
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
                glow::DEPTH_TEST,
                glow::CULL_FACE,
                glow::SCISSOR_TEST,
                glow::STENCIL_TEST,
            ] {
                gl.disable(capability);
            }
            gl.color_mask(true, true, true, true);
            if overlay {
                gl.enable(glow::BLEND);
                gl.blend_equation(glow::FUNC_ADD);
                gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            } else {
                gl.disable(glow::BLEND);
            }
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.use_program(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.disable(glow::BLEND);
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
