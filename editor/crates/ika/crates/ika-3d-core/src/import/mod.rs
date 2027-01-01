//! Unified 3D asset importers (OBJ+MTL, glTF 2.0/GLB/VRM, FBX via ufbx, OpenUSD)
//! normalizing imported geometry, rigs, morphs, and animations into Z-up meters.

#[cfg(all(feature = "fbx", not(target_arch = "wasm32")))]
pub mod fbx;
#[cfg(feature = "gltf")]
pub mod gltf;
#[cfg(feature = "obj")]
pub mod obj;
#[cfg(feature = "obj")]
mod stl;
#[cfg(feature = "usd")]
pub mod usd;

use std::path::Path;

use crate::Ika3dError;
use crate::asset::SceneAsset;

/// Up-axis hint for formats without explicit axis metadata (like Wavefront OBJ).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceUpAxis {
    /// Auto-detect from format spec (glTF/VRM = Y-up, FBX/USD = file metadata, OBJ = Y-up).
    #[default]
    Auto,
    YUp,
    ZUp,
}

/// Builder-style import configuration shared across all 3D formats.
#[derive(Clone, Copy, Debug)]
pub struct ImportOptions {
    pub up_axis: SourceUpAxis,
    /// Extra scale factor applied after converting to meters (default `1.0`).
    pub unit_scale: f32,
    /// When true, center and normalize mesh bounds to a unit sphere (legacy compatibility).
    pub normalize_unit_sphere: bool,
    pub auto_humanoid: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self {
            up_axis: SourceUpAxis::Auto,
            unit_scale: 1.0,
            normalize_unit_sphere: false,
            auto_humanoid: true,
        }
    }
}

impl ImportOptions {
    pub fn with_up_axis(mut self, axis: SourceUpAxis) -> Self {
        self.up_axis = axis;
        self
    }

    pub fn with_unit_scale(mut self, scale: f32) -> Self {
        self.unit_scale = scale;
        self
    }

    pub fn with_normalize_unit_sphere(mut self, normalize: bool) -> Self {
        self.normalize_unit_sphere = normalize;
        self
    }
}

/// Supported 3D container formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelFormat {
    Obj,
    Stl,
    Gltf,
    Glb,
    Vrm,
    Fbx,
    Usd,
}

impl ModelFormat {
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "obj" => Some(Self::Obj),
            "stl" => Some(Self::Stl),
            "gltf" => Some(Self::Gltf),
            "glb" => Some(Self::Glb),
            "vrm" => Some(Self::Vrm),
            "fbx" => Some(Self::Fbx),
            "usd" | "usda" | "usdc" | "usdz" => Some(Self::Usd),
            _ => None,
        }
    }

    pub fn sniff_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"glTF") {
            return Some(Self::Glb);
        }
        if bytes.starts_with(b"Kaydara FBX Binary") || bytes.starts_with(b"; FBX ") {
            return Some(Self::Fbx);
        }
        if bytes.starts_with(b"PXR-USDC") || bytes.starts_with(b"#usda ") {
            return Some(Self::Usd);
        }
        None
    }
}

/// Resolver for sidecar files (`.mtl`, external textures, `.bin` glTF buffers).
pub type ResourceResolver<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, String>;

/// Load a 3D asset from raw bytes with an optional extension hint and sidecar resolver.
pub fn load_bytes(
    bytes: &[u8],
    name: &str,
    extension: Option<&str>,
    options: ImportOptions,
    resolve_sidecar: Option<ResourceResolver<'_>>,
) -> Result<SceneAsset, Ika3dError> {
    let format = extension
        .and_then(ModelFormat::from_extension)
        .or_else(|| ModelFormat::sniff_bytes(bytes))
        .ok_or_else(|| Ika3dError::new(format!("unsupported 3D format for `{name}`")))?;
    match format {
        ModelFormat::Stl => {
            #[cfg(feature = "obj")]
            {
                stl::load(bytes, name, options)
            }
            #[cfg(not(feature = "obj"))]
            {
                Err(Ika3dError::new("STL import requires the obj feature"))
            }
        }
        ModelFormat::Obj => {
            #[cfg(feature = "obj")]
            {
                obj::parse_obj_bytes(bytes, name, options, resolve_sidecar)
            }
            #[cfg(not(feature = "obj"))]
            {
                Err(Ika3dError::new("OBJ import requires the `obj` feature"))
            }
        }
        ModelFormat::Gltf | ModelFormat::Glb | ModelFormat::Vrm => {
            #[cfg(feature = "gltf")]
            {
                gltf::load_gltf_bytes(bytes, name, options, resolve_sidecar)
            }
            #[cfg(not(feature = "gltf"))]
            {
                Err(Ika3dError::new(
                    "glTF/GLB/VRM import requires the `gltf` feature",
                ))
            }
        }
        ModelFormat::Fbx => {
            #[cfg(all(feature = "fbx", not(target_arch = "wasm32")))]
            {
                fbx::load_fbx_bytes(bytes, name, options, resolve_sidecar)
            }
            #[cfg(not(all(feature = "fbx", not(target_arch = "wasm32"))))]
            {
                Err(Ika3dError::new(
                    "FBX import requires native build with the `fbx` feature",
                ))
            }
        }
        ModelFormat::Usd => {
            #[cfg(feature = "usd")]
            {
                usd::load_usd_bytes(bytes, name, extension, options, resolve_sidecar)
            }
            #[cfg(not(feature = "usd"))]
            {
                Err(Ika3dError::new("OpenUSD import requires the `usd` feature"))
            }
        }
    }
}

/// Load a 3D asset from a filesystem path, automatically resolving sidecar `.mtl`/textures/`.bin`.
pub fn load_path(path: &Path, options: ImportOptions) -> Result<SceneAsset, Ika3dError> {
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let resolver = |relative: &str| {
        let joined = base_dir.join(relative);
        std::fs::read(&joined).map_err(|e| format!("failed to read {}: {e}", joined.display()))
    };
    load_path_with(path, options, &resolver, None)
}

/// Resolve sidecars through the caller and report any layers opened by OpenUSD itself.
pub fn load_path_with(
    path: &Path,
    options: ImportOptions,
    resolver: ResourceResolver<'_>,
    layers: Option<&mut Vec<String>>,
) -> Result<SceneAsset, Ika3dError> {
    #[cfg(not(feature = "usd"))]
    let _ = layers;
    #[cfg(feature = "usd")]
    if path
        .extension()
        .and_then(|e| e.to_str())
        .and_then(ModelFormat::from_extension)
        == Some(ModelFormat::Usd)
    {
        return usd::load_usd_path(path, options, resolver, layers);
    }
    let bytes = std::fs::read(path)
        .map_err(|e| Ika3dError::new(format!("failed to read {}: {e}", path.display())))?;
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    let ext = path.extension().and_then(|e| e.to_str());
    load_bytes(&bytes, name, ext, options, Some(resolver))
}
