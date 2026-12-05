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
    _source: Texture,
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
            _source: source.clone(),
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
            let previous_texture = gl.get_parameter_texture(glow::TEXTURE_BINDING_2D);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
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
            gl.bind_texture(glow::TEXTURE_2D, previous_texture);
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
    read_framebuffer: glow::NativeFramebuffer,
    frame: Option<ImportedTexture>,
}

impl Preview {
    pub fn new(
        gl: glow::Context,
        loader: fn(&str) -> *const std::ffi::c_void,
    ) -> Result<Self, String> {
        let composition = crate::preview::Composition::new()?;
        let read_framebuffer = unsafe { gl.create_framebuffer() }?;
        Ok(Self {
            gl,
            composition,
            loader,
            read_framebuffer,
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
        let gl = &self.gl;
        let [width, height] = size.map(|value| value as i32);
        let status = unsafe {
            let previous = gl.get_parameter_framebuffer(glow::READ_FRAMEBUFFER_BINDING);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.read_framebuffer));
            gl.framebuffer_texture_2d(
                glow::READ_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(imported.texture),
                0,
            );
            let status = gl.check_framebuffer_status(glow::READ_FRAMEBUFFER);
            if status == glow::FRAMEBUFFER_COMPLETE {
                let scissor = gl.is_enabled(glow::SCISSOR_TEST);
                gl.disable(glow::SCISSOR_TEST);
                // Vulkan rows start at the top of the preview.
                gl.blit_framebuffer(
                    0,
                    height,
                    width,
                    0,
                    0,
                    0,
                    width,
                    height,
                    glow::COLOR_BUFFER_BIT,
                    glow::NEAREST,
                );
                if scissor {
                    gl.enable(glow::SCISSOR_TEST);
                }
            }
            gl.framebuffer_texture_2d(
                glow::READ_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                None,
                0,
            );
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, previous);
            status
        };
        if status != glow::FRAMEBUFFER_COMPLETE {
            imported.destroy(gl);
            return Err(format!("Vulkan preview read framebuffer: 0x{status:x}"));
        }
        let error = unsafe { gl.get_error() };
        if error != glow::NO_ERROR {
            imported.destroy(gl);
            return Err(format!("Blit Vulkan preview to OpenGL: 0x{error:x}"));
        }
        if let Some(previous) = self.frame.replace(imported) {
            previous.destroy(gl);
        }
        Ok(())
    }

    pub fn destroy(self) {
        if let Some(frame) = self.frame {
            frame.destroy(&self.gl);
        }
        unsafe {
            self.gl.delete_framebuffer(self.read_framebuffer);
        }
    }
}
