//! Native hosts without a Fontconfig installation supply their font resources.
use quick_xml::{Writer, events::BytesText};
use serde::Deserialize;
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

#[derive(Clone, Deserialize, PartialEq, Eq)]
pub struct FontResources {
    pub directories: Vec<PathBuf>,
    pub sans_serif: (PathBuf, u32),
}

/// Call before creating native font maps or document-rendering workers.
/// Fontconfig retains the completed immutable configuration for all consumers,
/// including Pango and PDF rendering; no process environment is modified.
pub fn initialize(resources: &FontResources, cache: &Path) -> Result<(), String> {
    static CONFIGURATION: OnceLock<Result<(FontResources, PathBuf), String>> = OnceLock::new();
    let configured = CONFIGURATION
        .get_or_init(|| {
            if resources.directories.is_empty() {
                return Err("Native font directories are unavailable".into());
            }
            std::fs::create_dir_all(cache)
                .map_err(|error| format!("Create font cache: {error}"))?;
            let (path, index) = &resources.sans_serif;
            let family = font_family(path, *index)?;
            let xml = config_xml(&resources.directories, cache, &family)?;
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
            crate::set_host_font_resources(&resources.directories, cache);
            Ok((resources.clone(), cache.to_owned()))
        })
        .as_ref()
        .map_err(Clone::clone)?;
    if &configured.0 != resources || configured.1 != cache {
        return Err("Native font resources cannot change after initialization".into());
    }
    Ok(())
}

fn config_xml(directories: &[PathBuf], cache: &Path, family: &str) -> Result<CString, String> {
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
            for generic in ["sans-serif", "system-ui"] {
                xml.create_element("alias")
                    .with_attribute(("binding", "strong"))
                    .write_inner_content(|xml| {
                        xml.create_element("family")
                            .write_text_content(BytesText::new(generic))?;
                        xml.create_element("prefer").write_inner_content(|xml| {
                            xml.create_element("family")
                                .write_text_content(BytesText::new(family))?;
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

fn font_family(path: &Path, index: u32) -> Result<String, String> {
    let bytes = std::fs::read(path)
        .map_err(|error| format!("Read system font {}: {error}", path.display()))?;
    let face = ttf_parser::Face::parse(&bytes, index)
        .map_err(|error| format!("Read system font face {}: {error}", path.display()))?;
    face.names()
        .into_iter()
        .filter(|name| name.name_id == ttf_parser::name_id::FAMILY)
        .find_map(|name| name.to_string())
        .ok_or_else(|| format!("System font {} has no family name", path.display()))
}
