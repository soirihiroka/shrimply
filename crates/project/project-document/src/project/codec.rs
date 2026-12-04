use std::path::{Path, PathBuf};

use super::{Project, conversion};

const SHRIMP_MAGIC: &[u8; 8] = b"SHRIMP\0\x01";
const SHRIMP_VERSION: u32 = 7;
const HEADER_LEN: usize = SHRIMP_MAGIC.len() + size_of::<u32>();

pub fn is_project_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("shrimp"))
}

pub fn with_project_extension(mut path: PathBuf) -> PathBuf {
    if !is_project_path(&path) {
        path.set_extension("shrimp");
    }
    path
}

/// Encode a .shrimp container with asset paths appropriate to its destination.
pub fn encode_shrimp(project: &Project) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(SHRIMP_MAGIC);
    bytes.extend_from_slice(&SHRIMP_VERSION.to_le_bytes());
    rmp_serde::encode::write_named(&mut bytes, project)
        .map_err(|error| format!("could not encode MessagePack project: {error}"))?;
    Ok(bytes)
}

/// Decode a .shrimp container and migrate supported payloads to the current schema.
pub fn decode_shrimp(bytes: &[u8]) -> Result<Project, String> {
    let header = bytes
        .get(..HEADER_LEN)
        .filter(|header| header.starts_with(SHRIMP_MAGIC))
        .ok_or("not a supported .shrimp project file")?;
    let version = u32::from_le_bytes(
        header[SHRIMP_MAGIC.len()..]
            .try_into()
            .expect("container version has a fixed length"),
    );
    if version != SHRIMP_VERSION {
        return Err(format!(
            "unsupported .shrimp container version {version}; expected {SHRIMP_VERSION}"
        ));
    }
    conversion::from_messagepack(&bytes[HEADER_LEN..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Time, VisualItem, VisualTrack};

    #[test]
    fn loads_saved_projects_with_the_retired_vector_strategy() {
        let mut project = Project::default();
        let item = VisualItem::shape_item(project.canvas_size, Time::ZERO, Time::from_seconds(1));
        let id = item.id;
        project.video_tracks.push(VisualTrack {
            items: vec![item],
            ..Default::default()
        });

        use serde_value::Value::{Map, Seq, String};
        let bytes = encode_shrimp(&project).unwrap();
        let Map(mut saved) = rmp_serde::from_slice(&bytes[HEADER_LEN..]).unwrap() else {
            panic!("expected a named project");
        };
        let Some(Seq(tracks)) = saved.get_mut(&String("visual_tracks".into())) else {
            panic!("expected visual tracks");
        };
        let Map(track) = &mut tracks[0] else {
            panic!("expected a named track");
        };
        let Some(Seq(items)) = track.get_mut(&String("items".into())) else {
            panic!("expected visual items");
        };
        let Map(item) = &mut items[0] else {
            panic!("expected a named visual item");
        };
        item.insert(
            String("skia_drawing_strategy".into()),
            String("immediate".into()),
        );

        let mut bytes = bytes[..HEADER_LEN].to_vec();
        rmp_serde::encode::write_named(&mut bytes, &saved).unwrap();

        let loaded = decode_shrimp(&bytes).unwrap();
        assert_eq!(loaded.video_tracks[0].items.len(), 1);
        assert_eq!(loaded.video_tracks[0].items[0].id, id);
        let encoded = serde_json::to_value(&loaded).unwrap();
        let item = &encoded["visual_tracks"][0]["items"][0];
        assert!(item.is_object());
        assert!(item.get("skia_drawing_strategy").is_none());
    }
}
