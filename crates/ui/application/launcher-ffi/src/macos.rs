use super::{creation_document, project_settings_from_values};
use shrimply_project_document::creation::NewProject;
use std::ffi::{CStr, CString, c_char, c_void};

pub struct Request {
    pub project: NewProject,
    pub server: Option<String>,
}

pub struct Creation {
    servers: Vec<String>,
    result: Option<Request>,
    error: CString,
}

impl Creation {
    pub fn new(servers: Vec<String>) -> Self {
        Self {
            servers,
            result: None,
            error: CString::default(),
        }
    }

    pub fn document(&self) -> CString {
        CString::new(creation_document(&self.servers).to_string())
            .expect("creation JSON contains no NUL")
    }

    pub fn finish(self) -> Option<Request> {
        self.result
    }

    /// # Safety
    /// `context` is an exclusive borrow of a live `Creation`, and `name` is a
    /// nonnull UTF-8 C string. The returned error is borrowed until the next call.
    pub unsafe extern "C" fn submit(
        context: *mut c_void,
        name: *const c_char,
        location: i32,
        width: i32,
        height: i32,
        frame_rate: i32,
    ) -> *const c_char {
        let session = unsafe { &mut *context.cast::<Self>() };
        let name = unsafe { CStr::from_ptr(name) }
            .to_str()
            .expect("Swift project name is Unicode");
        let result = (|| -> Result<Request, String> {
            let (canvas_size, fps) = project_settings_from_values(width, height, frame_rate)?;
            let server = if location == 0 {
                None
            } else {
                let index = usize::try_from(location).map_err(|_| "Invalid project location")? - 1;
                Some(
                    session
                        .servers
                        .get(index)
                        .ok_or("Invalid project location")?
                        .clone(),
                )
            };
            Ok(Request {
                project: NewProject::from_settings(name, canvas_size, fps, &[])?,
                server,
            })
        })();
        match result {
            Ok(request) => {
                session.result = Some(request);
                std::ptr::null()
            }
            Err(error) => {
                session.error = CString::new(shrimply_i18n::text(&error).as_bytes())
                    .expect("project error contains no NUL");
                session.error.as_ptr()
            }
        }
    }
}
