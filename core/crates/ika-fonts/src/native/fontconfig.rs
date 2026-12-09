//! Native hosts without a Fontconfig installation supply their font resources.
use quick_xml::{Writer, events::BytesText};
use std::{
    ffi::{CString, c_char, c_void},
    io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[link(name = "fontconfig")]
unsafe extern "C" {
    fn FcConfigCreate() -> *mut c_void;
    fn FcConfigDestroy(config: *mut c_void);
    fn FcConfigParseAndLoadFromMemory(
        config: *mut c_void,
        xml: *const c_char,
        complain: i32,
    ) -> i32;
    fn FcConfigBuildFonts(config: *mut c_void) -> i32;
    fn FcConfigSetCurrent(config: *mut c_void) -> i32;
}

/// Call before creating native font maps or document-rendering workers.
/// Fontconfig retains the completed immutable configuration for all consumers,
/// including Pango and PDF rendering; no process environment is modified.
pub fn initialize(directories: &[PathBuf], cache: &Path) -> Result<(), String> {
    static CONFIGURATION: OnceLock<Result<(Vec<PathBuf>, PathBuf), String>> = OnceLock::new();
    let configured = CONFIGURATION
        .get_or_init(|| {
            if directories.is_empty() {
                return Err("Native font directories are unavailable".into());
            }
            std::fs::create_dir_all(cache)
                .map_err(|error| format!("Create font cache: {error}"))?;
            let xml = config_xml(directories, cache)?;
            let config = unsafe { FcConfigCreate() };
            if config.is_null() {
                return Err("Create native font configuration".into());
            }
            let configured = unsafe {
                FcConfigParseAndLoadFromMemory(config, xml.as_ptr(), 0) != 0
                    && FcConfigBuildFonts(config) != 0
                    && FcConfigSetCurrent(config) != 0
            };
            // FcConfigSetCurrent retains its own reference on success.
            unsafe {
                FcConfigDestroy(config);
            }
            if !configured {
                return Err("Initialize native font resources".into());
            }
            crate::set_host_font_resources(directories, cache);
            Ok((directories.to_vec(), cache.to_owned()))
        })
        .as_ref()
        .map_err(Clone::clone)?;
    if configured.0 != directories || configured.1 != cache {
        return Err("Native font resources cannot change after initialization".into());
    }
    Ok(())
}

fn config_xml(directories: &[PathBuf], cache: &Path) -> Result<CString, String> {
    #[cfg(target_os = "android")]
    let family = android_sans_family()?;
    let mut xml = Writer::new(Vec::new());
    xml.create_element("fontconfig")
        .write_inner_content(|xml| {
            let paths = directories.iter().map(|path| ("dir", path.as_path()));
            for (tag, path) in paths.chain(std::iter::once(("cachedir", cache))) {
                let path = path.to_str().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Font resource path is not UTF-8",
                    )
                })?;
                xml.create_element(tag)
                    .write_text_content(BytesText::new(path))?;
            }
            #[cfg(target_os = "android")]
            for generic in ["sans-serif", "system-ui"] {
                xml.create_element("alias")
                    .with_attribute(("binding", "strong"))
                    .write_inner_content(|xml| {
                        xml.create_element("family")
                            .write_text_content(BytesText::new(generic))?;
                        xml.create_element("prefer").write_inner_content(|xml| {
                            xml.create_element("family")
                                .write_text_content(BytesText::new(&family))?;
                            Ok(())
                        })?;
                        Ok(())
                    })?;
            }
            Ok(())
        })
        .map_err(|error| error.to_string())?;
    CString::new(xml.into_inner()).map_err(|_| "Font configuration contains a null byte".into())
}

#[cfg(target_os = "android")]
fn android_sans_family() -> Result<String, String> {
    use std::ffi::CStr;

    #[link(name = "android")]
    unsafe extern "C" {
        fn AFontMatcher_create() -> *mut c_void;
        fn AFontMatcher_destroy(matcher: *mut c_void);
        fn AFontMatcher_match(
            matcher: *const c_void,
            family: *const c_char,
            text: *const u16,
            length: u32,
            run_length: *mut u32,
        ) -> *mut c_void;
        fn AFont_getFontFilePath(font: *const c_void) -> *const c_char;
        fn AFont_getCollectionIndex(font: *const c_void) -> usize;
        fn AFont_close(font: *mut c_void);
    }

    // Ask Android which face it uses for a basic Latin glyph in the default family.
    let (path, index) = unsafe {
        let matcher = AFontMatcher_create();
        if matcher.is_null() {
            return Err("Create Android font matcher".into());
        }
        let font = AFontMatcher_match(
            matcher,
            c"sans-serif".as_ptr(),
            &u16::from(b'A'),
            1,
            std::ptr::null_mut(),
        );
        AFontMatcher_destroy(matcher);
        if font.is_null() {
            return Err("Match Android system sans-serif".into());
        }
        let path = CStr::from_ptr(AFont_getFontFilePath(font)).to_owned();
        let index = AFont_getCollectionIndex(font);
        AFont_close(font);
        (path, index)
    };
    let path = path.to_str().map_err(|error| error.to_string())?;
    let bytes =
        std::fs::read(path).map_err(|error| format!("Read Android font {path}: {error}"))?;
    let index = u32::try_from(index).map_err(|error| error.to_string())?;
    let face = ttf_parser::Face::parse(&bytes, index)
        .map_err(|error| format!("Read Android font face {path}: {error}"))?;
    face.names()
        .into_iter()
        .filter(|name| name.name_id == ttf_parser::name_id::FAMILY)
        .find_map(|name| name.to_string())
        .ok_or_else(|| format!("Android font {path} has no family name"))
}
