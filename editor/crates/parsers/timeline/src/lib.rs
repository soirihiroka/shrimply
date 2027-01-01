//! Detect and import editing timelines from other applications.
use panko_core::Fraction;
use shrimply_media_import::interchange::xml;
use shrimply_project_document::{CanvasSize, InterchangeDocument};
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImportKind {
    Kdenlive,
    Otio,
    Premiere,
    FinalCut,
    Xml,
    Resolve,
    Vegas,
}

const IMPORT_EXTENSIONS: &[(&str, ImportKind)] = &[
    ("kdenlive", ImportKind::Kdenlive),
    ("otio", ImportKind::Otio),
    ("prproj", ImportKind::Premiere),
    ("fcpxml", ImportKind::FinalCut),
    ("fcpxmld", ImportKind::FinalCut),
    ("xml", ImportKind::Xml),
    ("drp", ImportKind::Resolve),
    ("drt", ImportKind::Resolve),
    ("veg", ImportKind::Vegas),
];

pub fn extensions() -> impl Iterator<Item = &'static str> {
    IMPORT_EXTENSIONS.iter().map(|&(ext, _)| ext)
}

impl ImportKind {
    pub fn for_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?;
        IMPORT_EXTENSIONS
            .iter()
            .find_map(|(ext, kind)| extension.eq_ignore_ascii_case(ext).then_some(*kind))
    }

    /// OTIO needs the destination canvas and frame rate before its timeline can be read.
    pub fn parse(
        self,
        path: &Path,
        settings: Option<(CanvasSize, Fraction)>,
    ) -> Result<InterchangeDocument, String> {
        match self {
            Self::Kdenlive => shrimply_kdenlive_parser::from_file(path).map_err(|e| e.to_string()),
            Self::Otio => {
                let (canvas, fps) = settings.ok_or("OTIO requires a canvas size and frame rate")?;
                shrimply_otio_parser::from_file(path, canvas, fps)
            }
            Self::Premiere => shrimply_premiere_parser::from_file(path),
            Self::FinalCut => shrimply_fcpxml_parser::from_file(path),
            Self::Xml => {
                let source = xml::read_file(path)?;
                let document = xml::parse_str(path, &source)?;
                match document.root_element().tag_name().name() {
                    "fcpxml" => shrimply_fcpxml_parser::from_document(path, &document),
                    "xmeml" => shrimply_premiere_parser::from_xmeml_document(path, &document),
                    _ => Err("Choose an FCPXML or Final Cut Pro 7 XML timeline.".into()),
                }
            }
            Self::Resolve => shrimply_resolve_parser::from_file(path),
            Self::Vegas => shrimply_vegas_parser::from_file(path),
        }
    }
}
