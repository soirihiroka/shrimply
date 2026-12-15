//! Read completed native analysis snapshots during import. The frame renderer
//! accesses immutable masks only, never a database or the browser filesystem.
use crate::masks::{FILL_CACHE_VERSION, MASK_CACHE_VERSION, MASK_SIZE, decode_mask};
use shrimply_project_document::project::{ItemAddress, Project};
use std::{collections::HashMap, path::Path, sync::Arc};
use uuid::Uuid;

pub fn accepts(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|v| v.to_str()),
        Some("sam2-masks.sqlite" | "transparent-fill-masks.sqlite")
    )
}

type Masks<T> = HashMap<(Uuid, i64), Frame<T>>;
pub(crate) struct Frame<T> {
    key: Arc<str>,
    mask: Arc<[T]>,
}

#[derive(Default)]
pub struct Imported {
    pub(crate) sam2: Masks<i8>,
    pub(crate) fill: Masks<u8>,
    pub inputs: HashMap<Uuid, (u64, u64)>,
}

// Native cache keys include host-specific paths and file metadata. Record
// the browser input at import so edits cannot keep using an earlier mask.
fn input(
    project: &Project,
    item: &shrimply_project_document::project::VideoItem,
    index: usize,
) -> Option<(u64, u64)> {
    use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};
    use std::hash::{Hash, Hasher};
    let ModifierEffect::Raster(effect) = &item.modifiers.get(index)?.effect else {
        return None;
    };
    let (generation, prompt) = match &**effect {
        RasterModifierEffect::Sam2(v) => (v.analysis_generation, v.prompt_signature()),
        RasterModifierEffect::TransparentFill(v) => (v.analysis_generation, v.prompt_signature()),
        _ => return None,
    };
    if generation == 0 {
        return None;
    }
    let mut source = item.clone();
    source.modifiers.truncate(index);
    let mut hash = shrimply_project_document::settings_hasher(&source);
    prompt.hash(&mut hash);
    project.fps.hash(&mut hash);
    [project.canvas_size.width, project.canvas_size.height].hash(&mut hash);
    if let Some(file) = item
        .file
        .project_path()
        .and_then(|name| project.asset_files.get(name))
    {
        file.snapshot().ok().hash(&mut hash);
    }
    Some((generation, hash.finish()))
}

impl Imported {
    pub async fn read(
        path: &Path,
        bytes: Vec<u8>,
        project: &Project,
        saved: Option<HashMap<Uuid, (u64, u64)>>,
        cooperate: impl AsyncFnMut() -> Result<(), String>,
    ) -> Result<Self, String> {
        let sam = path
            .file_name()
            .is_some_and(|name| name == "sam2-masks.sqlite");
        let [w, h] = [project.canvas_size.width, project.canvas_size.height];
        let sql = if sam {
            format!(
                "SELECT masks.cache_key, frame, mask FROM masks INNER JOIN analyses USING(cache_key) WHERE cache_version={MASK_CACHE_VERSION}"
            )
        } else {
            format!(
                "SELECT masks.cache_key, frame, png FROM masks INNER JOIN analyses USING(cache_key) WHERE cache_version={FILL_CACHE_VERSION} AND width={w} AND height={h}"
            )
        };
        let mut result = Self::default();
        for address in crate::sequence::video_item_addresses(project)? {
            let Some(item) = project.video_item(&address) else {
                continue;
            };
            for (index, modifier) in item.modifiers.iter().enumerate() {
                if let Some(signature) = input(project, item, index)
                    && saved
                        .as_ref()
                        .is_none_or(|inputs| inputs.get(&modifier.id) == Some(&signature))
                {
                    result.inputs.insert(modifier.id, signature);
                }
            }
        }
        let mut budget = 128 * 1024 * 1024usize;
        ebi_data::sqlite::query_snapshot(
            bytes,
            &sql,
            |row| {
                let key = row.get::<&str>(0).map_err(|e| e.to_string())?;
                let frame = row.get::<i64>(1).map_err(|e| e.to_string())?;
                let data = row.get_value(2);
                let Some(bytes) = data.to_blob() else {
                    return Ok(());
                };
                let mut parts = key.split(':');
                let version = parts.next();
                let Some(id) = parts.next().and_then(|s| Uuid::parse_str(s).ok()) else {
                    return Ok(());
                };
                let Some(&(generation, _)) = result.inputs.get(&id) else {
                    return Ok(());
                };
                let version = version.and_then(|s| s.parse().ok());
                let count = if sam {
                    if version != Some(MASK_CACHE_VERSION)
                        || parts.next().and_then(|v| v.parse().ok()) != Some(generation)
                        || parts
                            .next()
                            .and_then(|v| u64::from_str_radix(v, 16).ok())
                            .is_none()
                        || parts.next().and_then(|v| v.parse().ok()) != Some(w)
                        || parts.next().and_then(|v| v.parse().ok()) != Some(h)
                        || parts.next().is_some()
                        || bytes.len() != (MASK_SIZE * MASK_SIZE) as usize
                    {
                        return Ok(());
                    }
                    bytes.len()
                } else {
                    if version != Some(FILL_CACHE_VERSION)
                        || parts
                            .next()
                            .and_then(|v| u64::from_str_radix(v, 16).ok())
                            .is_none()
                        || parts.next().is_some()
                    {
                        return Ok(());
                    }
                    crate::masks::packed_mask_len(w, h)
                };
                budget = budget
                    .checked_sub(count)
                    .ok_or("Analysis snapshot exceeds 128 MiB of decoded masks")?;
                let duplicate = if sam {
                    result
                        .sam2
                        .insert(
                            (id, frame),
                            Frame {
                                key: key.into(),
                                mask: bytes.iter().map(|&v| v as i8).collect(),
                            },
                        )
                        .is_some()
                } else {
                    result
                        .fill
                        .insert(
                            (id, frame),
                            Frame {
                                key: key.into(),
                                mask: decode_mask(bytes, w, h)?.into(),
                            },
                        )
                        .is_some()
                };
                if duplicate {
                    return Err(format!("Ambiguous analysis for modifier {id}"));
                }
                Ok(())
            },
            cooperate,
        )
        .await?;
        if result.sam2.is_empty() && result.fill.is_empty() {
            return Err(format!(
                "No completed masks for {w}×{h} in {}",
                path.display()
            ));
        }
        Ok(result)
    }
}

pub(crate) fn lookup<T>(
    project: &Project,
    address: &ItemAddress,
    id: Uuid,
    frame: i64,
    select: impl Fn(&Imported) -> &Masks<T>,
) -> Result<(String, Option<Arc<[T]>>), String> {
    let Some(item) = project.video_item(address) else {
        return Ok((String::new(), None));
    };
    let Some(signature) = item
        .modifiers
        .iter()
        .position(|m| m.id == id)
        .and_then(|idx| input(project, item, idx))
    else {
        return Ok((String::new(), None));
    };
    let mut results = project
        .asset_files
        .values()
        .filter_map(|asset| asset.browser_media::<Imported>())
        .filter(|a| a.inputs.get(&id) == Some(&signature))
        .filter_map(|a| select(a).get(&(id, frame)));
    let Some(mask) = results.next() else {
        return Ok((String::new(), None));
    };
    if results.next().is_some() {
        return Err(format!("Multiple analysis files for {}", address.item_id()));
    }
    Ok((mask.key.to_string(), Some(mask.mask.clone())))
}
