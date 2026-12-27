//! Pure-Rust parser for PaintTool SAI 1 (`.sai`) and PaintTool SAI 2 (`.sai2`) files.
//!
//! Supports:
//! - PaintTool SAI 1.x `.sai` across all four VFS container revisions
//!   (`VFS-0002`, `VFS-0001`, `VFS-0000`, `SCDF`/`FSIF`), PackBits RLE 32x32
//!   16-bit premultiplied RGBA & Mask tiles, folder hierarchy, sublayers,
//!   linework strokes, and embedded `BM32` thumbnails.
//! - PaintTool SAI 2 `.sai2` across both canvas header revisions
//!   (`SAI-CANVAS-REV00` and `SAI-CANVAS-TYPE0`), `dpcm` & `raw` 32x32 16-bit
//!   layer/mask/floater tiles, `intg` 256x256 integrated composite images,
//!   `thum` JPEG thumbnails, `hist` metadata, all 35 blend modes, layer effects,
//!   paper textures, text/vector/ruler chunks, and folder hierarchy.

pub(crate) mod io;
pub mod pixel;
pub mod sai1;
pub mod sai2;

use std::fmt;

pub use pixel::{
    CHANNEL_MAX, MaskGrid, MaskImage, MaskTile, PixelBounds, RgbaImage, RgbaTile, TILE_PIXELS,
    TILE_SIZE, TileGrid,
};
pub use sai1::vfs::Sai1VfsVersion;
pub use sai2::Sai2Version;

/// Detected file format revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Sai1(Sai1VfsVersion),
    Sai2(Sai2Version),
}

/// Errors produced when parsing a `.sai` or `.sai2` document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidMagic,
    UnexpectedEof,
    InvalidCanvasDimensions { width: u32, height: u32 },
    MissingEntry(String),
    CorruptData(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic => write!(f, "not a recognized SAI or SAI2 file"),
            Self::UnexpectedEof => write!(f, "unexpected end of file"),
            Self::InvalidCanvasDimensions { width, height } => {
                write!(f, "invalid canvas dimensions {width}x{height}")
            }
            Self::MissingEntry(path) => write!(f, "missing SAI1 VFS entry {path}"),
            Self::CorruptData(msg) => write!(f, "corrupt SAI data: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

/// Canvas alpha/paper model (`header[0x11] & 7` in SAI 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorModel {
    /// Transparent canvas (4-channel BGRA `intg`, background modes `0..=4`).
    Rgba,
    /// Opaque paper canvas (3-channel BGR `intg`, background modes `0..=2`: white/black/custom).
    Rgb,
}

/// Canvas physical size display unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeUnit {
    Pixels,
    Inch,
    Centimeter,
    Millimeter,
}

impl SizeUnit {
    pub(crate) fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Inch,
            2 => Self::Centimeter,
            3 => Self::Millimeter,
            _ => Self::Pixels,
        }
    }
}

/// Canvas resolution unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolutionUnit {
    PixelsPerInch,
    PixelsPerCm,
}

impl ResolutionUnit {
    pub(crate) fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::PixelsPerCm,
            _ => Self::PixelsPerInch,
        }
    }
}

/// SAI 2 canvas color-mixing / blending math mode (`header[0x3c..0x40]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMixMode {
    Normal,
    Vivid,
    Deep,
    Multiply,
    Ver1,
}

impl ColorMixMode {
    pub(crate) fn from_sai2_tag(tag: [u8; 4]) -> Self {
        match &tag {
            b"vivd" => Self::Vivid,
            b"deep" => Self::Deep,
            b"mult" => Self::Multiply,
            b"ver1" => Self::Ver1,
            _ => Self::Normal,
        }
    }
}

/// Canvas-level metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasInfo {
    pub width: u32,
    pub height: u32,
    /// Resolution value in [`ResolutionUnit`] (`pixels/inch` or `pixels/cm`).
    pub dpi: f64,
    pub size_unit: SizeUnit,
    pub resolution_unit: ResolutionUnit,
    pub color_model: ColorModel,
    pub background_mode: u8,
    pub background_color: u32,
    pub color_mix_mode: ColorMixMode,
}

/// Layer kind (`FUN_14011f1b0` / `FUN_14011f230` in SAI2; `FUN_140137fb0` in SAI1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerKind {
    Normal,
    Folder,
    Linework,
    Shape,
    Text,
    PerspectiveRuler,
    PerspectiveGrid,
    SymmetryRuler,
    SelectionMask,
    LayerMask,
}

impl LayerKind {
    pub(crate) fn from_sai2_tag(tag: [u8; 4]) -> Self {
        match &tag {
            b"mask" => Self::SelectionMask,
            b"lmsk" => Self::LayerMask,
            b"fold" => Self::Folder,
            b"liwk" => Self::Linework,
            b"shap" => Self::Shape,
            b"text" => Self::Text,
            b"pers" => Self::PerspectiveRuler,
            b"grid" => Self::PerspectiveGrid,
            b"symm" => Self::SymmetryRuler,
            _ => Self::Normal,
        }
    }
}

/// All 35 PaintTool SAI 1 & SAI 2 layer blend modes (`FUN_14011f2c0` / `FUN_14011f440`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendMode {
    PassThrough,
    Normal,
    Multiply,
    Screen,
    Overlay,
    /// SAI "Shade" (`sub `)
    Shade,
    /// SAI "Shine" / SAI1 "Luminosity" (`add `)
    Shine,
    /// SAI "Shade/Shine" / SAI1 "Lumi & Shade" (`sbad` / SAI1 `adsb`)
    ShadeShine,
    /// SAI "Burn" (`burn`)
    SaiBurn,
    /// SAI "Dodge" (`ddge`)
    SaiDodge,
    /// SAI "Burn/Dodge" (`bndg`)
    SaiBurnDodge,
    Darken,
    ColorBurn,
    LinearBurn,
    DarkerColor,
    Lighten,
    ColorDodge,
    LinearDodge,
    LighterColor,
    SoftLight,
    HardLight,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Difference,
    Exclusion,
    /// Standard Photoshop-style Subtract (`fsub`)
    Subtract,
    Divide,
    Hue,
    Saturation,
    Color,
    Luminosity,
    /// Legacy SAI 2 "Intense Light" / Hard Mix (`ilit`)
    IntenseLight,
    /// Legacy SAI 2 "Color Difference" (`cdif`)
    ColorDifference,
}

impl BlendMode {
    pub(crate) fn from_sai2_tag(tag: [u8; 4]) -> Self {
        match &tag {
            b"pass" => Self::PassThrough,
            b"norm" => Self::Normal,
            b"mult" => Self::Multiply,
            b"scrn" => Self::Screen,
            b"over" => Self::Overlay,
            b"sub " => Self::Shade,
            b"add " => Self::Shine,
            b"sbad" => Self::ShadeShine,
            b"burn" => Self::SaiBurn,
            b"ddge" => Self::SaiDodge,
            b"bndg" => Self::SaiBurnDodge,
            b"dark" => Self::Darken,
            b"cbrn" => Self::ColorBurn,
            b"lbrn" => Self::LinearBurn,
            b"drkc" => Self::DarkerColor,
            b"litn" => Self::Lighten,
            b"cddg" => Self::ColorDodge,
            b"lddg" => Self::LinearDodge,
            b"litc" => Self::LighterColor,
            b"slit" => Self::SoftLight,
            b"hlit" => Self::HardLight,
            b"vlit" => Self::VividLight,
            b"llit" => Self::LinearLight,
            b"plit" => Self::PinLight,
            b"hmix" => Self::HardMix,
            b"diff" => Self::Difference,
            b"excl" => Self::Exclusion,
            b"fsub" => Self::Subtract,
            b"fdiv" => Self::Divide,
            b"hue " => Self::Hue,
            b"sat " => Self::Saturation,
            b"col " => Self::Color,
            b"lum " => Self::Luminosity,
            b"ilit" => Self::IntenseLight,
            b"cdif" => Self::ColorDifference,
            _ => Self::Normal,
        }
    }

    pub(crate) fn from_sai1_u32(tag: u32) -> Self {
        match tag {
            0x70617373 => Self::PassThrough, // 'pass'
            0x6e6f726d => Self::Normal,      // 'norm'
            0x6d756c20 => Self::Multiply,    // 'mul '
            0x7363726e => Self::Screen,      // 'scrn'
            0x6f766572 => Self::Overlay,     // 'over'
            0x73756220 => Self::Shade,       // 'sub '
            0x61646420 => Self::Shine,       // 'add '
            0x61647362 => Self::ShadeShine,  // 'adsb'
            _ => Self::Normal,
        }
    }
}

/// Boolean layer state and lock flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerFlags {
    pub visible: bool,
    pub clipping: bool,
    pub preserve_opacity: bool,
    pub lock_pixels: bool,
    pub lock_position: bool,
    pub lock_all: bool,
    pub selection_source: bool,
    pub folder_open: bool,
    pub selected: bool,
}

/// Watercolor / vivid fringe effect parameters (`frng` / SAI1 `peff`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FringeKind {
    Watercolor,
    Vivid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FringeEffect {
    pub kind: FringeKind,
    pub width: u16,
    pub strength: u16,
}

/// Color binary effect parameters (`ceff` -> `cbin`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorBinaryEffect {
    pub threshold: u32,
}

/// Layer effects attached to a layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerEffects {
    pub fringe: Option<FringeEffect>,
    pub color_binary: Option<ColorBinaryEffect>,
}

/// Paper texture parameters attached to a layer (`ptex` / SAI1 `texn`+`texp`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaperTexture {
    pub name: String,
    pub strength: u16,
    pub scale: u16,
    pub invert: bool,
}

/// Floating pixel buffer (active selection/transform) attached to a layer (`lflo` + `fpix`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FloatingPixels {
    pub id: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub pixels: TileGrid,
}

/// Layer mask attached to a layer (`lmsk` + `mpix`, or SAI1 sublayer).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerMask {
    pub id: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub enabled: bool,
    pub linked: bool,
    pub default_filled: bool,
    pub pixels: MaskGrid,
    pub floating: Option<MaskGrid>,
}

/// A single control point in a SAI 1 linework stroke (`FUN_1400ba010`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineworkPoint {
    /// Canvas X coordinate in pixels (`i32` 16.16 fixed-point / 65536.0).
    pub x: f64,
    /// Canvas Y coordinate in pixels (`i32` 16.16 fixed-point / 65536.0).
    pub y: f64,
    /// Relative stroke pressure (`0.0..=2.0`, default `~1.0`).
    pub pressure: f64,
    pub sharp_corner: bool,
    pub flags: u8,
}

/// A single stroke in a SAI 1 linework layer (`FUN_140137d60` + `FUN_1400b9e50`).
#[derive(Clone, Debug, PartialEq)]
pub struct LineworkStroke {
    /// Brush edge/kind (`0`..=`4`).
    pub kind: u32,
    /// Stroke width in pixels (`i32` 16.16 fixed-point / 65536.0).
    pub width: f32,
    /// Stroke density (`0.0..=1.0`, `i32` 24.8 fixed-point / 256.0).
    pub density: f32,
    /// Premultiplied 16-bit BGRA color (`0..=0x4000`).
    pub color_bgra14: [u16; 4],
    pub points: Vec<LineworkPoint>,
}

/// Raw tagged sub-record preserved for forward compatibility.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaggedRecord {
    pub tag: [u8; 4],
    pub data: Vec<u8>,
}

/// Ink/brush parameters attached to a SAI 2 `liwk` stroke (`inkd` + `inko` in `FUN_1400ac680`).
#[derive(Clone, Debug, PartialEq)]
pub struct VectorInk {
    pub size: f32,
    pub density: f32,
    pub hardness: f32,
    pub brush_kind: u32,
    pub scale: f32,
    pub strength: u8,
    pub raw_inkd: [u8; 24],
    pub raw_inko: Vec<u8>,
}

/// Per-control-point auxiliary sub-node in a SAI 2 vector path (`FUN_1400ac370`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VectorSubNode {
    pub id: u32,
    pub data: [u8; 20],
}

/// A single Bezier control point in a SAI 2 vector path (`0x3c` bytes, `FUN_1400a6690`).
#[derive(Clone, Debug, PartialEq)]
pub struct VectorControlPoint {
    pub id: u32,
    pub position: [f64; 2],
    pub handle_in: [f64; 2],
    pub handle_out: [f64; 2],
    pub pressure: f32,
    pub density: f32,
    pub flags: u32,
    pub sub_nodes: Vec<VectorSubNode>,
}

/// A single sub-path inside a SAI 2 `liwk` stroke or `shap` shape (`FUN_1400acb70`).
#[derive(Clone, Debug, PartialEq)]
pub struct VectorPath {
    pub id: u32,
    pub owner_id: u32,
    pub prev_id: u32,
    pub flags: u32,
    pub header: [u8; 20],
    pub control_points: Vec<VectorControlPoint>,
}

/// A parsed stroke (`strk`) or shape (`shap`) element inside a SAI 2 `liwk`/`shap` chunk.
#[derive(Clone, Debug, PartialEq)]
pub struct VectorObject {
    pub tag: [u8; 4],
    pub id: u32,
    pub order_id: u32,
    /// Stroke (`scol`) or fill (`fcol`) premultiplied 16-bit BGRA color (`0..=0x4000`).
    pub color_bgra14: [u16; 4],
    pub ink: Option<VectorInk>,
    pub symmetry: Option<Vec<u8>>,
    pub paths: Vec<VectorPath>,
    pub extra_records: Vec<TaggedRecord>,
}

/// Parsed SAI 2 vector chunk (`liwk` or `shap`).
#[derive(Clone, Debug, PartialEq)]
pub struct VectorChunkData {
    pub objects: Vec<VectorObject>,
    pub extra_records: Vec<TaggedRecord>,
}

/// Style state for a styled run inside a SAI 2 `text` layer (`FUN_140066ac0` + `FUN_1401f9980`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextStyle {
    /// Index into [`TextLayerData::fonts`].
    pub font_index: Option<u32>,
    /// Font size in points/units (opcode `0x05` `val / 100.0`, or legacy `0x03` `val`).
    pub font_size: f64,
    /// 24-bit text color from opcode `0x04` (`0x00RRGGBB` / Win32 `COLORREF` payload).
    pub color: u32,
    /// Raw style bitmask from opcode `0x02`.
    pub flags: u32,
}

impl TextStyle {
    pub fn bold(&self) -> bool {
        (self.flags & 0x04) != 0
    }

    pub fn italic(&self) -> bool {
        (self.flags & 0x08) != 0
    }

    pub fn underline(&self) -> bool {
        (self.flags & 0x10) != 0
    }

    pub fn strikeout(&self) -> bool {
        (self.flags & 0x20) != 0
    }
}

/// A contiguous run of text sharing the same [`TextStyle`].
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    pub style: TextStyle,
    pub text: String,
}

/// Parsed SAI 2 `text` chunk (`FUN_14011fa30` + `FUN_140066ac0`).
#[derive(Clone, Debug, PartialEq)]
pub struct TextLayerData {
    /// Anchor position `(x, y)` in canvas coordinates.
    pub position: [f64; 2],
    /// Vertical text layout (`flags[0] != 0`).
    pub vertical: bool,
    /// Bitmap/pixel-sized font mode (`flags[1] != 0`).
    pub pixel_sized: bool,
    pub cursor_pos: Option<[i32; 2]>,
    /// 2x2 affine transform matrix `[m00, m01, m10, m11]`.
    pub transform: Option<[f64; 4]>,
    /// Font family table referenced by [`TextStyle::font_index`].
    pub fonts: Vec<String>,
    /// Styled text runs decoded from the `data` -> `text` token stream.
    pub runs: Vec<TextRun>,
    /// Concatenated plain Unicode text across all runs.
    pub plain_text: String,
    pub extra_records: Vec<TaggedRecord>,
}

/// Parsed SAI 2 `pers` perspective ruler chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerspectiveRulerData {
    pub vanishing_point_count: u32,
    pub raw_header: Box<[u8]>,
    pub extra: Vec<TaggedRecord>,
}

/// Parsed SAI 2 `grid` perspective grid chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PerspectiveGridData {
    pub vanishing_point_count: u32,
    pub grid_kind: u32,
    pub raw_header: Box<[u8]>,
    pub extra: Vec<TaggedRecord>,
}

/// Parsed SAI 2 `symm` symmetry ruler chunk.
#[derive(Clone, Debug, PartialEq)]
pub struct SymmetryRulerData {
    pub params: [u32; 4],
    pub angle: f64,
    pub divisions: u32,
    pub mode: u8,
    pub mirror: bool,
    pub extra: Vec<TaggedRecord>,
}

/// SAI 2 `hist` recovery/history linkage metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryInfo {
    pub key_name: String,
    pub uuid: [u8; 16],
    pub revision: u64,
}

/// Embedded canvas thumbnail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Thumbnail {
    /// Decoded RGBA8 thumbnail (SAI 1 `/thumbnail`).
    Rgba8(RgbaImage),
    /// Embedded JPEG/JFIF thumbnail (SAI 2 `thum` with `jssf` codec).
    Jpeg {
        width: u32,
        height: u32,
        bytes: Vec<u8>,
    },
}

/// Embedded integrated/flattened canvas composite image (SAI 2 `intg` chunk).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IntegratedImage {
    /// Decoded RGBA8 image (`dpcm` or `raw`).
    Rgba8(RgbaImage),
    /// Embedded JPEG/JFIF bytes (`jssf`).
    Jpeg(Vec<u8>),
}

/// A single layer (or folder/ruler) in top-to-bottom UI stacking order.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub id: u32,
    pub name: String,
    pub name_number: u32,
    pub kind: LayerKind,
    pub parent_id: Option<u32>,
    pub folder_depth: u8,
    pub link_group_id: u32,
    pub blend_mode: BlendMode,
    /// Layer opacity in `0..=100`.
    pub opacity: u8,
    pub origin_x: i32,
    pub origin_y: i32,
    pub flags: LayerFlags,
    pub effects: LayerEffects,
    pub paper_texture: Option<PaperTexture>,
    pub pixels: Option<TileGrid>,
    pub floating: Option<FloatingPixels>,
    pub mask: Option<LayerMask>,
    pub linework: Option<Vec<LineworkStroke>>,
    pub vector_data: Option<VectorChunkData>,
    pub text: Option<TextLayerData>,
    pub perspective_ruler: Option<PerspectiveRulerData>,
    pub perspective_grid: Option<PerspectiveGridData>,
    pub symmetry_ruler: Option<SymmetryRulerData>,
    pub extra_records: Vec<TaggedRecord>,
}

/// Parsed PaintTool SAI 1 or SAI 2 document.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub format: Format,
    pub canvas: CanvasInfo,
    pub active_layer_id: u32,
    pub selection_source_layer_id: u32,
    /// Layers in top-to-bottom UI order (folders precede their children).
    /// Reverse this slice for bottom-to-top compositing order.
    pub layers: Vec<Layer>,
    /// Standalone canvas selection mask, if present.
    pub selection_mask: Option<MaskGrid>,
    pub thumbnail: Option<Thumbnail>,
    pub integrated: Option<IntegratedImage>,
    pub history: Option<HistoryInfo>,
}

/// Detect whether `data` is a SAI 2 (`TYPE0`/`REV00`) or SAI 1 (`VFS-0002`..`SCDF`) file.
pub fn detect_format(data: &[u8]) -> Option<Format> {
    if let Some(v) = sai2::detect_version(data) {
        return Some(Format::Sai2(v));
    }
    if let Ok(vfs) = sai1::vfs::Vfs::open(data) {
        return Some(Format::Sai1(vfs.version()));
    }
    None
}

/// Auto-detect and parse either a PaintTool SAI 1 (`.sai`) or SAI 2 (`.sai2`) file.
pub fn parse(data: &[u8]) -> Result<Document, Error> {
    if sai2::detect_version(data).is_some() {
        sai2::parse(data)
    } else {
        sai1::parse(data)
    }
}

/// Parse a PaintTool SAI 1.x (`.sai`) file.
pub fn parse_sai1(data: &[u8]) -> Result<Document, Error> {
    sai1::parse(data)
}

/// Parse a PaintTool SAI 2 (`.sai2`) file (both `REV00` and `TYPE0`).
pub fn parse_sai2(data: &[u8]) -> Result<Document, Error> {
    sai2::parse(data)
}
