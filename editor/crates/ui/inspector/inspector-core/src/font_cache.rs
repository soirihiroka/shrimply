use hashbrown::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub use ika_fonts::catalog::FontAxis;
use ika_fonts::catalog::{self, FontFace};
use reqwest::Url;
use shrimply_project_document::project::{
    FontFamily as ProjectFontFamily, Project, VideoItemContent,
};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_rpc::db::{self, DbConnection, Row, params};
use tempfile::TempDir;

#[cfg(not(target_arch = "wasm32"))]
const CACHE_DATABASE_NAME: &str = "google-fonts.sqlite3";
#[cfg(not(target_arch = "wasm32"))]
const DATABASE_VERSION: i64 = 1;
#[cfg(not(target_arch = "wasm32"))]
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_RESPONSE_BYTES: usize = 256 * 1024 * 1024;
const GOOGLE_FONTS_CSS_ENDPOINT: &str = "https://fonts.googleapis.com/css2";

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum FontSource {
    Local,
    Google,
}

#[derive(Clone, Debug)]
pub struct FontFamily {
    pub name: String,
    pub source: FontSource,
    pub revision: i64,
}

#[derive(Clone, Debug, Default)]
pub struct FontCapabilities {
    pub axes: Vec<FontAxis>,
}

pub struct FontCatalog {
    pub families: Vec<FontFamily>,
    pub cache_error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GoogleFamily {
    pub name: String,
    repository_path: String,
    faces: Vec<GoogleFace>,
}

#[derive(Clone, Debug, PartialEq)]
struct GoogleFace {
    filename: String,
    style: String,
    weight: i32,
    source_url: Option<Url>,
}

#[cfg(not(target_arch = "wasm32"))]
pub use installed::*;
#[cfg(not(target_arch = "wasm32"))]
mod installed {
    use super::*;
    struct DownloadedFace {
        metadata: GoogleFace,
        source_url: String,
        data: Vec<u8>,
        axes: Vec<FontAxis>,
    }

    pub struct MaterializedFamily {
        name: String,
        directory: TempDir,
        paths: Vec<PathBuf>,
    }

    static ACTIVE_FAMILIES: OnceLock<Mutex<HashMap<String, TempDir>>> = OnceLock::new();
    static GOOGLE_FAMILY_CATALOG: OnceLock<Mutex<Option<Vec<FontFamily>>>> = OnceLock::new();

    pub struct ProjectFontActivation(async_channel::Receiver<()>);

    impl ProjectFontActivation {
        pub fn finished(&self) -> bool {
            !matches!(self.0.try_recv(), Err(async_channel::TryRecvError::Empty))
        }
    }

    pub fn activate_project_google_fonts(
        project: &Project,
        default_font: &ProjectFontFamily,
    ) -> Option<ProjectFontActivation> {
        let families = project_google_fonts(project, default_font);
        if families.is_empty() {
            return None;
        }
        let (sender, receiver) = async_channel::bounded(1);
        std::thread::spawn(move || {
            for family in families {
                if let Err(error) = activate_named_google_family(&family) {
                    tracing::warn!(family, "Could not activate project Google font: {error}");
                }
            }
            let _ = sender.send_blocking(());
        });
        Some(ProjectFontActivation(receiver))
    }

    pub fn activate_named_google_family(name: &str) -> Result<String, String> {
        let family = match cached_family(name)? {
            Some(family) => family,
            None => download_google_family(&lookup_google_family(name)?)?,
        };
        Ok(activate_selection(family, None)?.name)
    }

    pub fn available_families() -> FontCatalog {
        static LOCAL_FAMILIES: OnceLock<Vec<FontFamily>> = OnceLock::new();
        let mut families = LOCAL_FAMILIES
            .get_or_init(|| {
                catalog::installed_families()
                    .into_iter()
                    .map(|name| FontFamily {
                        name,
                        source: FontSource::Local,
                        revision: 0,
                    })
                    .collect()
            })
            .clone();
        let catalog = GOOGLE_FAMILY_CATALOG.get_or_init(Default::default);
        let cached = catalog
            .lock()
            .expect("Google font catalog cache lock died")
            .clone()
            .map_or_else(cached_google_families, Ok);
        let cache_error = match cached {
            Ok(cached) => {
                *catalog.lock().expect("Google font catalog cache lock died") =
                    Some(cached.clone());
                families.extend(cached);
                None
            }
            Err(error) => Some(error),
        };
        families.sort_by_cached_key(|f| (f.name.to_lowercase(), f.source == FontSource::Google));
        families.dedup_by(|l, r| l.source == r.source && l.name.eq_ignore_ascii_case(&r.name));
        FontCatalog {
            families,
            cache_error,
        }
    }

    pub fn activate_selection(
        family: FontFamily,
        lookup: Option<&GoogleFamily>,
    ) -> Result<FontFamily, String> {
        if family.source == FontSource::Local {
            return Ok(family);
        }
        let family = if family.revision < 0 {
            let metadata = lookup
                .filter(|m| m.name.eq_ignore_ascii_case(&family.name))
                .ok_or("Google font metadata is no longer available")?;
            download_google_family(metadata)?
        } else {
            family
        };
        activate_family(materialize_family(&family.name)?)?;
        Ok(family)
    }

    fn project_google_fonts(
        project: &Project,
        default_font: &ProjectFontFamily,
    ) -> HashSet<String> {
        let mut families = HashSet::new();
        let mut add = |list: &[ProjectFontFamily]| {
            for family in list {
                if let ProjectFontFamily::GoogleFonts { name } = family
                    && !name.trim().is_empty()
                {
                    families.insert(name.clone());
                }
            }
        };
        for item in project
            .video_tracks
            .iter()
            .chain(
                project
                    .folded_sequences
                    .iter()
                    .flat_map(|s| &s.video_tracks),
            )
            .flat_map(|t| &t.items)
        {
            match &item.content {
                VideoItemContent::Text(text) => add(&text.font_families),
                VideoItemContent::Asciinema(ac) => add(&ac.font_families),
                _ => {}
            }
            for modifier in &item.modifiers {
                if let shrimply_visual_modifiers::ModifierEffect::Scene3d(effect) = &modifier.effect
                    && let shrimply_visual_modifiers::scene_3d::Scene3dModifierEffect::Text(text) =
                        &**effect
                {
                    add(&text.font_families);
                }
            }
        }
        add(std::slice::from_ref(default_font));
        families
    }

    pub fn lookup_google_family(input: &str) -> Result<GoogleFamily, String> {
        let query = normalize_google_query(input)?;
        shrimply_rpc::block_on(lookup_css_family(&query))
            .map_err(|e| format!("could not query Google Fonts: {e}"))?
    }

    pub fn download_google_family(family: &GoogleFamily) -> Result<FontFamily, String> {
        let faces = shrimply_rpc::block_on(async {
            let mut filenames = HashSet::new();
            let mut faces = Vec::new();
            let client = shrimply_compute_client::http_client();
            for face in &family.faces {
                if !filenames.insert(face.filename.clone()) {
                    continue;
                }
                let url = face
                    .source_url
                    .clone()
                    .ok_or_else(|| format!("{} has no download URL", face.filename))?;
                let response = client
                    .get(url.clone())
                    .timeout(REQUEST_TIMEOUT)
                    .header(reqwest::header::USER_AGENT, "Shrimply Google Fonts")
                    .send()
                    .await
                    .map_err(|e| format!("could not download {}: {e}", face.filename))?;
                if !response.status().is_success() {
                    return Err(format!(
                        "could not download {}: HTTP {}",
                        face.filename,
                        response.status()
                    ));
                }
                let data =
                    shrimply_compute_client::read_limited(response, MAX_RESPONSE_BYTES).await?;
                let font = FontFace::new(data.clone(), 0, MAX_RESPONSE_BYTES)
                    .map_err(|e| format!("{}: {e}", face.filename))?;
                faces.push(DownloadedFace {
                    metadata: face.clone(),
                    source_url: url.to_string(),
                    data,
                    axes: font.axes(),
                });
            }
            if faces.is_empty() {
                return Err(format!(
                    "Google Fonts returned no files for {}",
                    family.name
                ));
            }
            Ok(faces)
        })
        .map_err(|e| format!("could not download Google Fonts: {e}"))??;
        store_family(family, &faces)
    }

    fn preview_google_family(family: &GoogleFamily) -> Result<FontFace, String> {
        shrimply_rpc::block_on(async {
            let client = shrimply_compute_client::http_client();
            for face in family.faces.iter().rev() {
                let Some(url) = face.source_url.as_ref() else {
                    continue;
                };
                let response = client
                    .get(url.clone())
                    .timeout(REQUEST_TIMEOUT)
                    .header(reqwest::header::USER_AGENT, "Shrimply Google Fonts")
                    .send()
                    .await
                    .map_err(|e| format!("could not download {} preview: {e}", family.name))?;
                if response.status().is_success()
                    && let Ok(face) = FontFace::new(
                        shrimply_compute_client::read_limited(response, MAX_RESPONSE_BYTES).await?,
                        0,
                        MAX_RESPONSE_BYTES,
                    )
                {
                    return Ok(face);
                }
            }
            Err(format!(
                "Google Fonts returned no usable preview for {}",
                family.name
            ))
        })
        .map_err(|e| format!("could not download {} preview: {e}", family.name))?
    }

    fn google_family_row(r: &Row) -> Result<FontFamily, String> {
        Ok(FontFamily {
            name: r.get(0).map_err(|e| e.to_string())?,
            source: FontSource::Google,
            revision: r.get(1).map_err(|e| e.to_string())?,
        })
    }

    pub fn cached_google_families() -> Result<Vec<FontFamily>, String> {
        db::run(async {
            let conn = connection().await?;
            db::query_all(
                &conn,
                "SELECT name, revision FROM families ORDER BY name COLLATE NOCASE",
                (),
                google_family_row,
            )
            .await
            .map_err(database_error)
        })
    }

    pub fn cached_family(name: &str) -> Result<Option<FontFamily>, String> {
        db::run(async {
            let conn = connection().await?;
            db::query_optional(
                &conn,
                "SELECT name, revision FROM families WHERE name = ?1 COLLATE NOCASE",
                [name],
            )
            .await
            .map_err(database_error)?
            .map(|row| google_family_row(&row).map_err(database_error))
            .transpose()
        })
    }

    fn cached_preview_face(name: &str) -> Result<FontFace, String> {
        let blobs = db::run(async {
            let conn = connection().await?;
            db::query_all(
                &conn,
                "SELECT data FROM font_files WHERE family = ?1 COLLATE NOCASE \
                 ORDER BY CASE style WHEN 'normal' THEN 0 ELSE 1 END, ABS(weight - 400), filename",
                [name],
                |r| r.get::<Vec<u8>>(0).map_err(|e| e.to_string()),
            )
            .await
            .map_err(database_error)
        })?;
        blobs
            .into_iter()
            .filter_map(|data| FontFace::new(data, 0, MAX_RESPONSE_BYTES).ok())
            .find(|face| face.covers('A'))
            .ok_or_else(|| format!("cached font {name} has no usable Latin preview face"))
    }

    pub fn preview_face(
        name: &str,
        source: FontSource,
        revision: i64,
        lookup: Option<&GoogleFamily>,
    ) -> Result<FontFace, String> {
        match source {
            FontSource::Local => FontFace::installed(name),
            FontSource::Google if revision < 0 => preview_google_family(
                lookup
                    .filter(|l| l.name.eq_ignore_ascii_case(name))
                    .ok_or_else(|| format!("Google font {name} preview is unavailable"))?,
            ),
            FontSource::Google => cached_preview_face(name),
        }
    }

    pub fn cached_capabilities(name: &str) -> Result<FontCapabilities, String> {
        let axes = db::run(async {
            let conn = connection().await?;
            db::query_all(
                &conn,
                "SELECT tag, MIN(minimum), AVG(default_value), MAX(maximum) \
                 FROM font_axes WHERE family = ?1 COLLATE NOCASE GROUP BY tag ORDER BY tag",
                [name],
                |r| {
                    Ok(FontAxis {
                        tag: r.get(0).map_err(|e| e.to_string())?,
                        minimum: r.get::<f64>(1).map_err(|e| e.to_string())? as f32,
                        default: r.get::<f64>(2).map_err(|e| e.to_string())? as f32,
                        maximum: r.get::<f64>(3).map_err(|e| e.to_string())? as f32,
                    })
                },
            )
            .await
            .map_err(database_error)
        })?;
        Ok(FontCapabilities { axes })
    }

    pub fn local_capabilities(name: &str) -> FontCapabilities {
        static CAPABILITIES: OnceLock<Mutex<HashMap<String, FontCapabilities>>> = OnceLock::new();
        let cache = CAPABILITIES.get_or_init(Default::default);
        if let Some(c) = cache
            .lock()
            .expect("local font capability cache lock died")
            .get(name)
            .cloned()
        {
            return c;
        }
        let c = FontCapabilities {
            axes: catalog::installed_axes(name),
        };
        cache
            .lock()
            .expect("local font capability cache lock died")
            .insert(name.into(), c.clone());
        c
    }

    pub fn materialize_family(name: &str) -> Result<MaterializedFamily, String> {
        let (canonical, files) = db::run(async {
            let conn = connection().await?;
            let canonical: String = db::query_optional(
                &conn,
                "SELECT name FROM families WHERE name = ?1 COLLATE NOCASE",
                [name],
            )
            .await
            .map_err(database_error)?
            .ok_or_else(|| database_error(db::Error::QueryReturnedNoRows))?
            .get(0)
            .map_err(database_error)?;
            let files = db::query_all(
                &conn,
                "SELECT filename, data FROM font_files WHERE family = ?1 ORDER BY filename",
                [canonical.as_str()],
                |r| {
                    Ok((
                        r.get::<String>(0).map_err(|e| e.to_string())?,
                        r.get::<Vec<u8>>(1).map_err(|e| e.to_string())?,
                    ))
                },
            )
            .await
            .map_err(database_error)?;
            Ok((canonical, files))
        })?;
        let directory = tempfile::Builder::new()
            .prefix("shrimply-fonts-")
            .tempdir_in(runtime_font_temp_root()?)
            .map_err(|e| format!("could not create runtime font directory: {e}"))?;
        let mut paths = Vec::with_capacity(files.len());
        for (filename, data) in files {
            let (filename, data) = native_font_file(&filename, data)?;
            let path = directory.path().join(filename);
            fs::write(&path, data)
                .map_err(|e| format!("could not materialize {}: {e}", path.display()))?;
            paths.push(path);
        }
        Ok(MaterializedFamily {
            name: canonical,
            directory,
            paths,
        })
    }

    fn native_font_file(filename: &str, data: Vec<u8>) -> Result<(PathBuf, Vec<u8>), String> {
        let filename = PathBuf::from(
            Path::new(filename)
                .file_name()
                .ok_or("cached font has an invalid filename")?,
        );
        let web_font = matches!(data.get(..4), Some(b"wOFF" | b"wOF2"));
        let data = catalog::sfnt(data, MAX_RESPONSE_BYTES)?;
        let filename = if web_font {
            filename.with_extension(match data.get(..4) {
                Some(b"OTTO") => "sfnt.otf",
                Some(b"ttcf") => "sfnt.ttc",
                _ => "sfnt.ttf",
            })
        } else {
            filename
        };
        Ok((filename, data))
    }

    pub fn activate_family(family: MaterializedFamily) -> Result<(), String> {
        let mut active = ACTIVE_FAMILIES
            .get_or_init(Default::default)
            .lock()
            .expect("active font registry lock died");
        if !active.contains_key(&family.name) {
            ika_fonts::register_application_fonts(&family.paths)?;
            active.insert(family.name, family.directory);
        }
        Ok(())
    }

    fn store_family(family: &GoogleFamily, faces: &[DownloadedFace]) -> Result<FontFamily, String> {
        let revision = db::run(async {
            let mut conn = connection().await?;
            db::write_tx(&mut conn, database_error, async |tx| {
                let revision = db::query_optional(
                    tx,
                    "SELECT revision FROM families WHERE name = ?1 COLLATE NOCASE",
                    [family.name.as_str()],
                )
                .await
                .map_err(database_error)?
                .map(|r| r.get::<i64>(0).map_err(database_error))
                .transpose()?
                .unwrap_or(0)
                    + 1;
                tx.execute(
                    "INSERT INTO families(name, repository_path, revision) VALUES(?1, ?2, ?3) \
                     ON CONFLICT(name) DO UPDATE SET repository_path = excluded.repository_path, revision = excluded.revision",
                    params![family.name.as_str(), family.repository_path.as_str(), revision],
                )
                .await
                .map_err(database_error)?;
                for sql in [
                    "DELETE FROM font_files WHERE family = ?1 COLLATE NOCASE",
                    "DELETE FROM font_axes WHERE family = ?1 COLLATE NOCASE",
                ] {
                    tx.execute(sql, [family.name.as_str()])
                        .await
                        .map_err(database_error)?;
                }
                for face in faces {
                    tx.execute(
                        "INSERT INTO font_files(family, filename, style, weight, source_url, data) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            family.name.as_str(),
                            face.metadata.filename.as_str(),
                            face.metadata.style.as_str(),
                            i64::from(face.metadata.weight),
                            face.source_url.as_str(),
                            face.data.as_slice(),
                        ],
                    )
                    .await
                    .map_err(database_error)?;
                    for axis in &face.axes {
                        tx.execute(
                            "INSERT INTO font_axes(family, filename, tag, minimum, default_value, maximum) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                            params![
                                family.name.as_str(),
                                face.metadata.filename.as_str(),
                                axis.tag.as_str(),
                                f64::from(axis.minimum),
                                f64::from(axis.default),
                                f64::from(axis.maximum),
                            ],
                        )
                        .await
                        .map_err(database_error)?;
                    }
                }
                Ok(revision)
            })
            .await
        })?;
        if let Some(cache) = GOOGLE_FAMILY_CATALOG.get() {
            cache
                .lock()
                .expect("Google font catalog cache lock died")
                .take();
        }
        Ok(FontFamily {
            name: family.name.clone(),
            source: FontSource::Google,
            revision,
        })
    }

    async fn connection() -> Result<DbConnection, String> {
        let path = shrimply_path_core::cache_directory()?.join(CACHE_DATABASE_NAME);
        let conn = db::open(&path)
            .await
            .map_err(|e| format!("could not open font cache {}: {e}", path.display()))?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS families(name TEXT PRIMARY KEY COLLATE NOCASE, repository_path TEXT NOT NULL, revision INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS font_files(family TEXT NOT NULL REFERENCES families(name) ON DELETE CASCADE, filename TEXT NOT NULL, style TEXT NOT NULL, weight INTEGER NOT NULL, source_url TEXT NOT NULL, data BLOB NOT NULL, PRIMARY KEY(family, filename));
             CREATE TABLE IF NOT EXISTS font_axes(family TEXT NOT NULL, filename TEXT NOT NULL, tag TEXT NOT NULL, minimum REAL NOT NULL, default_value REAL NOT NULL, maximum REAL NOT NULL, PRIMARY KEY(family, filename, tag), FOREIGN KEY(family, filename) REFERENCES font_files(family, filename) ON DELETE CASCADE);",
        )
        .await
        .map_err(database_error)?;
        let version: i64 = db::query_optional(&conn, "PRAGMA user_version", ())
            .await
            .map_err(database_error)?
            .map(|r| r.get::<i64>(0).map_err(database_error))
            .transpose()?
            .unwrap_or(0);
        if version == 0 {
            conn.pragma_update("user_version", DATABASE_VERSION)
                .await
                .map_err(database_error)?;
        } else if version != DATABASE_VERSION {
            return Err(format!("unsupported Google font cache version {version}"));
        }
        Ok(conn)
    }

    pub(crate) fn runtime_font_temp_root() -> Result<PathBuf, String> {
        let dir = shrimply_path_core::cache_directory()?.join("fonts-runtime");
        fs::create_dir_all(&dir)
            .map_err(|e| format!("could not create font temp directory: {e}"))?;
        Ok(dir)
    }

    async fn lookup_css_family(requested: &str) -> Result<GoogleFamily, String> {
        let client = shrimply_compute_client::http_client();
        for spec in [
            format!("{requested}:ital,wght@0,100..900;1,100..900"),
            format!("{requested}:wght@100..900"),
            requested.to_string(),
        ] {
            let mut url = Url::parse(GOOGLE_FONTS_CSS_ENDPOINT)
                .map_err(|e| format!("invalid Google Fonts CSS endpoint: {e}"))?;
            url.query_pairs_mut().append_pair("family", &spec);
            let response = client
                .get(url)
                .timeout(REQUEST_TIMEOUT)
                .header(
                    reqwest::header::USER_AGENT,
                    "Mozilla/5.0 Shrimply Google Fonts",
                )
                .send()
                .await
                .map_err(|e| format!("could not query Google Fonts: {e}"))?;
            if response.status() == reqwest::StatusCode::BAD_REQUEST {
                continue;
            }
            if !response.status().is_success() {
                return Err(format!("Google Fonts returned {}", response.status()));
            }
            let css = shrimply_compute_client::read_limited(response, MAX_RESPONSE_BYTES).await?;
            let css = std::str::from_utf8(&css)
                .map_err(|e| format!("Google Fonts CSS is not UTF-8: {e}"))?;
            let faces = parse_css_faces(css, requested)?;
            if !faces.is_empty() {
                return Ok(GoogleFamily {
                    name: requested.into(),
                    repository_path: GOOGLE_FONTS_CSS_ENDPOINT.into(),
                    faces,
                });
            }
        }
        Err(format!("No Google font named {requested}"))
    }

    fn parse_css_faces(css: &str, requested: &str) -> Result<Vec<GoogleFace>, String> {
        let mut faces = Vec::new();
        let mut urls = HashSet::new();
        for block in css
            .split("@font-face")
            .skip(1)
            .filter_map(|b| b.split('}').next())
        {
            let family =
                css_property(block, "font-family").map_or("", |v| v.trim_matches(['\'', '"']));
            if !family.eq_ignore_ascii_case(requested) {
                continue;
            }
            let Some(raw_url) = css_property(block, "src")
                .and_then(|s| s.split("url(").nth(1))
                .and_then(|v| v.split(')').next())
                .map(|v| v.trim_matches(['\'', '"']))
            else {
                continue;
            };
            let url = Url::parse(raw_url)
                .map_err(|e| format!("Google Fonts returned an invalid font URL: {e}"))?;
            if url.scheme() != "https" || url.host_str() != Some("fonts.gstatic.com") {
                return Err("Google Fonts returned an unexpected font host".into());
            }
            if !urls.insert(url.clone()) {
                continue;
            }
            let ext = Path::new(url.path())
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("woff2");
            faces.push(GoogleFace {
                filename: format!("font-{}.{ext}", faces.len()),
                style: css_property(block, "font-style").unwrap_or("normal").into(),
                weight: css_property(block, "font-weight")
                    .and_then(|w| w.split_whitespace().next()?.parse().ok())
                    .unwrap_or(400),
                source_url: Some(url),
            });
        }
        Ok(faces)
    }

    fn css_property<'a>(block: &'a str, name: &str) -> Option<&'a str> {
        block.split(';').find_map(|decl| {
            let (prop, val) = decl.split_once(':')?;
            (prop.trim().trim_start_matches('{').trim() == name).then(|| val.trim())
        })
    }

    fn database_error(error: impl std::fmt::Display) -> String {
        format!("Google font cache error: {error}")
    }
}

pub fn matching_families(
    families: &[FontFamily],
    query: &str,
    lookup: Option<&GoogleFamily>,
) -> Vec<FontFamily> {
    let query = normalized_search(query);
    let mut visible: Vec<_> = families
        .iter()
        .filter(|f| query.is_empty() || f.name.to_lowercase().contains(&query))
        .cloned()
        .collect();
    if let Some(lookup) = lookup
        && !visible
            .iter()
            .any(|f| f.source == FontSource::Google && f.name.eq_ignore_ascii_case(&lookup.name))
    {
        visible.push(FontFamily {
            name: lookup.name.clone(),
            source: FontSource::Google,
            revision: -1,
        });
    }
    visible
}

pub fn google_lookup_needed(families: &[FontFamily], query: &str) -> bool {
    !query.trim().is_empty()
        && normalize_google_query(query).map_or(true, |q| {
            !families
                .iter()
                .any(|f| f.source == FontSource::Google && f.name.eq_ignore_ascii_case(&q))
        })
}

pub fn project_family(family: &FontFamily) -> ProjectFontFamily {
    let name = family.name.clone();
    match family.source {
        FontSource::Local => ProjectFontFamily::Local { name },
        FontSource::Google => ProjectFontFamily::GoogleFonts { name },
    }
}

pub fn normalize_google_query(input: &str) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter a Google font family name".into());
    }
    let family = if input.contains("://") {
        let url = Url::parse(input).map_err(|e| format!("invalid font URL: {e}"))?;
        if url.scheme() != "https" || url.host_str() != Some("fonts.google.com") {
            return Err("Only HTTPS fonts.google.com specimen URLs are supported".into());
        }
        let segments: Vec<_> = url
            .path_segments()
            .map(Iterator::collect)
            .unwrap_or_default();
        let specimen = segments
            .iter()
            .position(|s| *s == "specimen")
            .ok_or("Google Fonts URL must point to /specimen/FAMILY")?;
        segments
            .get(specimen + 1)
            .ok_or("Google Fonts URL must include a family after /specimen/")?
            .replace('+', " ")
    } else {
        input.replace('+', " ")
    };
    let family = family.split_whitespace().collect::<Vec<_>>().join(" ");
    if family.is_empty() {
        Err("Enter a Google font family name".into())
    } else {
        Ok(family)
    }
}

fn normalized_search(value: &str) -> String {
    normalize_google_query(value)
        .unwrap_or_else(|_| value.trim().replace('+', " "))
        .to_lowercase()
}

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::*;

pub fn capabilities(family: &ProjectFontFamily) -> FontCapabilities {
    #[cfg(not(target_arch = "wasm32"))]
    if let ProjectFontFamily::GoogleFonts { name } = family {
        return cached_capabilities(name).unwrap_or_default();
    }
    local_capabilities(family.name())
}
