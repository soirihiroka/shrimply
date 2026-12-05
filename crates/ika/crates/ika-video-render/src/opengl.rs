use crate::Texture;
use glow::HasContext;
pub use ika_wgpu::scene::ImageSampling;
#[cfg(target_os = "linux")]
use std::os::fd::IntoRawFd;
#[cfg(windows)]
use std::os::windows::io::AsRawHandle;

#[cfg(target_os = "linux")]
const HANDLE_TYPE: u32 = 0x9586; // GL_HANDLE_TYPE_OPAQUE_FD_EXT
#[cfg(windows)]
const HANDLE_TYPE: u32 = 0x9587; // GL_HANDLE_TYPE_OPAQUE_WIN32_EXT
const DEDICATED_MEMORY_OBJECT_EXT: u32 = 0x9581;
const TEXTURE_TILING_EXT: u32 = 0x9580;
const OPTIMAL_TILING_EXT: i32 = 0x9584;
const LAYOUT_GENERAL_EXT: u32 = 0x958d;
const NUM_DEVICE_UUIDS_EXT: u32 = 0x9596;
const DEVICE_UUID_EXT: u32 = 0x9597;
const DRIVER_UUID_EXT: u32 = 0x9598;

struct ImportedTexture {
    pub source: Texture,
    memory: u32,
    semaphore: u32,
    pub texture: glow::NativeTexture,
    delete_memory: unsafe extern "system" fn(i32, *const u32),
    delete_semaphore: unsafe extern "system" fn(i32, *const u32),
}

impl ImportedTexture {
    pub fn new(
        gl: &glow::Context,
        source: &Texture,
        proc_address: impl Fn(&str) -> *const std::ffi::c_void,
    ) -> Result<Self, String> {
        #[cfg(target_os = "linux")]
        let extensions = ["GL_EXT_memory_object_fd", "GL_EXT_semaphore_fd"];
        #[cfg(windows)]
        let extensions = ["GL_EXT_memory_object_win32", "GL_EXT_semaphore_win32"];
        for extension in extensions {
            if !gl.supported_extensions().contains(extension) {
                return Err(format!("OpenGL driver lacks {extension}"));
            }
        }
        macro_rules! function {
            ($name:literal, $type:ty) => {{
                let address = proc_address($name);
                if address.is_null() {
                    return Err(format!("OpenGL driver lacks {}", $name));
                }
                unsafe { std::mem::transmute::<*const std::ffi::c_void, $type>(address) }
            }};
        }
        let get_uuid = function!(
            "glGetUnsignedBytevEXT",
            unsafe extern "system" fn(u32, *mut u8)
        );
        let get_device_uuid = function!(
            "glGetUnsignedBytei_vEXT",
            unsafe extern "system" fn(u32, u32, *mut u8)
        );
        let (device_uuid, driver_uuid) = source.import_uuids();
        let mut gl_driver_uuid = [0; 16];
        unsafe { get_uuid(DRIVER_UUID_EXT, gl_driver_uuid.as_mut_ptr()) };
        let count = unsafe { gl.get_parameter_i32(NUM_DEVICE_UUIDS_EXT) };
        let same_device = (0..count.max(0) as u32).any(|index| {
            let mut uuid = [0; 16];
            unsafe { get_device_uuid(DEVICE_UUID_EXT, index, uuid.as_mut_ptr()) };
            uuid == device_uuid
        });
        if !same_device || gl_driver_uuid != driver_uuid {
            return Err(
                "OpenGL and Vulkan must use the same GPU and driver for preview texture sharing"
                    .into(),
            );
        }
        let error = unsafe { gl.get_error() };
        if error != glow::NO_ERROR {
            return Err(format!("Query OpenGL device identity: 0x{error:x}"));
        }
        let create_memory = function!(
            "glCreateMemoryObjectsEXT",
            unsafe extern "system" fn(i32, *mut u32)
        );
        let delete_memory = function!(
            "glDeleteMemoryObjectsEXT",
            unsafe extern "system" fn(i32, *const u32)
        );
        let memory_parameter = function!(
            "glMemoryObjectParameterivEXT",
            unsafe extern "system" fn(u32, u32, *const i32)
        );
        #[cfg(target_os = "linux")]
        let import_memory = function!(
            "glImportMemoryFdEXT",
            unsafe extern "system" fn(u32, u64, u32, i32)
        );
        #[cfg(windows)]
        let import_memory = function!(
            "glImportMemoryWin32HandleEXT",
            unsafe extern "system" fn(u32, u64, u32, *mut std::ffi::c_void)
        );
        let texture_storage = function!(
            "glTexStorageMem2DEXT",
            unsafe extern "system" fn(u32, i32, u32, i32, i32, u32, u64)
        );
        let create_semaphore = function!(
            "glGenSemaphoresEXT",
            unsafe extern "system" fn(i32, *mut u32)
        );
        let delete_semaphore = function!(
            "glDeleteSemaphoresEXT",
            unsafe extern "system" fn(i32, *const u32)
        );
        #[cfg(target_os = "linux")]
        let import_semaphore = function!(
            "glImportSemaphoreFdEXT",
            unsafe extern "system" fn(u32, u32, i32)
        );
        #[cfg(windows)]
        let import_semaphore = function!(
            "glImportSemaphoreWin32HandleEXT",
            unsafe extern "system" fn(u32, u32, *mut std::ffi::c_void)
        );
        let wait_semaphore = function!(
            "glWaitSemaphoreEXT",
            unsafe extern "system" fn(u32, u32, *const u32, u32, *const u32, *const u32)
        );
        let (memory, allocation_size, semaphore) = source.export()?;
        let texture = unsafe { gl.create_texture() }?;
        let mut imported = Self {
            source: source.clone(),
            memory: 0,
            semaphore: 0,
            texture,
            delete_memory,
            delete_semaphore,
        };
        unsafe {
            create_memory(1, &mut imported.memory);
            create_semaphore(1, &mut imported.semaphore);
            memory_parameter(imported.memory, DEDICATED_MEMORY_OBJECT_EXT, &1);
            #[cfg(target_os = "linux")]
            let handle = memory.into_raw_fd();
            #[cfg(windows)]
            let handle = memory.as_raw_handle();
            import_memory(imported.memory, allocation_size, HANDLE_TYPE, handle);
            let error = gl.get_error();
            if error != glow::NO_ERROR {
                #[cfg(target_os = "linux")]
                libc::close(handle);
                imported.destroy(gl);
                return Err(format!("Import Vulkan memory into OpenGL: 0x{error:x}"));
            }
            #[cfg(target_os = "linux")]
            let handle = semaphore.into_raw_fd();
            #[cfg(windows)]
            let handle = semaphore.as_raw_handle();
            import_semaphore(imported.semaphore, HANDLE_TYPE, handle);
            let error = gl.get_error();
            if error != glow::NO_ERROR {
                #[cfg(target_os = "linux")]
                libc::close(handle);
                imported.destroy(gl);
                return Err(format!("Import Vulkan semaphore into OpenGL: 0x{error:x}"));
            }
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, TEXTURE_TILING_EXT, OPTIMAL_TILING_EXT);
            texture_storage(
                glow::TEXTURE_2D,
                source.levels() as i32,
                glow::RGBA8,
                source.width() as i32,
                source.height() as i32,
                imported.memory,
                0,
            );
            wait_semaphore(
                imported.semaphore,
                0,
                std::ptr::null(),
                1,
                &texture.0.get(),
                &LAYOUT_GENERAL_EXT,
            );
            let error = gl.get_error();
            if error != glow::NO_ERROR {
                imported.destroy(gl);
                return Err(format!(
                    "Prepare Vulkan texture for OpenGL: OpenGL error 0x{error:x}"
                ));
            }
        }
        Ok(imported)
    }
    pub fn destroy(self, gl: &glow::Context) {
        unsafe {
            gl.delete_texture(self.texture);
            (self.delete_memory)(1, &self.memory);
            (self.delete_semaphore)(1, &self.semaphore);
        }
    }
}

/// Display an Ika preview in the current toolkit OpenGL framebuffer.
pub struct Preview {
    gl: glow::Context,
    composition: crate::preview::Composition,
    loader: fn(&str) -> *const std::ffi::c_void,
    program: glow::NativeProgram,
    vao: glow::NativeVertexArray,
    frame: Option<ImportedTexture>,
}

impl Preview {
    pub fn new(
        gl: glow::Context,
        loader: fn(&str) -> *const std::ffi::c_void,
    ) -> Result<Self, String> {
        let composition = crate::preview::Composition::new()?;
        let program = display_program(&gl)?;
        let vao = unsafe { gl.create_vertex_array() }
            .inspect_err(|_| unsafe { gl.delete_program(program) })?;
        Ok(Self {
            gl,
            composition,
            loader,
            program,
            vao,
            frame: None,
        })
    }

    /// Render all layers on Vulkan and draw the completed GPU texture into the toolkit.
    pub fn draw(
        &mut self,
        size: [u32; 2],
        video: Option<(&crate::Buffer, [u32; 2])>,
        draw_canvas: impl FnOnce(&ika_wgpu::canvas::Canvas, Option<&wgpu::TextureView>),
    ) -> Result<(), String> {
        let texture = self.composition.compose(size, video, draw_canvas)?;
        let imported = ImportedTexture::new(&self.gl, &texture, self.loader)?;
        if let Some(previous) = self.frame.replace(imported) {
            previous.destroy(&self.gl);
        }
        let frame = self.frame.as_ref().expect("imported Ika preview image");
        let gl = &self.gl;
        unsafe {
            gl.viewport(0, 0, size[0] as i32, size[1] as i32);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::STENCIL_TEST);
            gl.color_mask(true, true, true, true);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_sampler(0, None);
            gl.bind_texture(glow::TEXTURE_2D, Some(frame.texture));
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
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.use_program(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
        Ok(())
    }

    pub fn destroy(self) {
        if let Some(frame) = self.frame {
            frame.destroy(&self.gl);
        }
        unsafe {
            self.gl.delete_vertex_array(self.vao);
            self.gl.delete_program(self.program);
        }
    }
}

fn display_program(gl: &glow::Context) -> Result<glow::NativeProgram, String> {
    const VERTEX: &str = concat!(
        "#version 330 core\n",
        r#"
        out vec2 uv;
        void main() {
            uv = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
            gl_Position = vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
        }
    "#
    );
    const FRAGMENT: &str = concat!(
        "#version 330 core\n",
        r#"
        in vec2 uv;
        uniform sampler2D pixels;
        out vec4 color;
        void main() { color = texture(pixels, uv); }
    "#
    );
    unsafe {
        let program = gl.create_program()?;
        let result = (|| {
            for (kind, source) in [
                (glow::VERTEX_SHADER, VERTEX),
                (glow::FRAGMENT_SHADER, FRAGMENT),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    let error = gl.get_shader_info_log(shader);
                    gl.delete_shader(shader);
                    return Err(error);
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            Ok(program)
        })();
        if result.is_err() {
            gl.delete_program(program);
        }
        result
    }
}
