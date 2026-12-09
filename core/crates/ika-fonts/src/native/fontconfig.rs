//! Native hosts without a Fontconfig installation supply their font resources.
use std::{
    ffi::{CString, c_char, c_void},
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
            let mut xml = String::from("<fontconfig>");
            for directory in directories {
                xml.push_str("<dir>");
                xml.push_str(&xml_path(directory)?);
                xml.push_str("</dir>");
            }
            #[cfg(target_os = "android")]
            {
                let family = xml_text(&android_sans_family()?);
                for generic in ["sans-serif", "system-ui"] {
                    xml.push_str(&format!(
                        "<alias binding=\"strong\"><family>{generic}</family><prefer>\
                         <family>{family}</family></prefer></alias>"
                    ));
                }
            }
            xml.push_str("<cachedir>");
            xml.push_str(&xml_path(cache)?);
            xml.push_str("</cachedir></fontconfig>");
            let xml = CString::new(xml).map_err(|_| "Font resource path contains a null byte")?;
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

fn xml_path(path: &Path) -> Result<String, String> {
    Ok(xml_text(
        path.to_str().ok_or("Font resource path is not UTF-8")?,
    ))
}

fn xml_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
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
