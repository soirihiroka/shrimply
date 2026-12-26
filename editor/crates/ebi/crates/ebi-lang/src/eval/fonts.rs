//! Resolve named font families through the official Google Fonts repository.
use super::*;
use std::collections::BTreeSet;

impl Runtime<'_, '_> {
    #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
    pub(super) fn prepare_default_font(&mut self, monospace: bool, span: Span) {
        let checked = if monospace {
            &mut self.default_monospace_checked
        } else {
            &mut self.default_sans_checked
        };
        if std::mem::replace(checked, true) {
            return;
        }
        let family = if monospace {
            ebi_core::Font::DEFAULT_MONOSPACE_FAMILY
        } else {
            ebi_core::Font::DEFAULT_SANS_SERIF_FAMILY
        };
        // A failed optional download must not invalidate the system-font fallback.
        if matches!(ebi_data::font::family_available(family), Ok(false))
            && self.load_google_family(family, span).is_err()
        {
            let Snapshot { reads, hashes, .. } = &mut *self.snapshot;
            reads.retain(|path, read| {
                if read.is_err() && source::is_google_font_resource(path) {
                    hashes.remove(path);
                    return false;
                }
                true
            });
        }
    }

    pub(super) fn load_google_family(
        &mut self,
        family: &str,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let slug: String = family
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .flat_map(char::to_lowercase)
            .collect();
        if slug.is_empty() || !slug.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
            return Ok(());
        }
        for license in ["ofl", "apache", "ufl"] {
            let directory =
                format!("https://raw.githubusercontent.com/google/fonts/main/{license}/{slug}");
            let metadata = format!("{directory}/METADATA.pb");
            let bytes = match self.snapshot.read(&metadata) {
                Ok(bytes) => bytes,
                Err(error) if error.contains("HTTP 404") || error.ends_with("does not exist") => {
                    self.snapshot.reads.remove(&metadata);
                    self.snapshot.hashes.remove(&metadata);
                    continue;
                }
                Err(error) => return self.fail("S201", error, span),
            };
            let version = self.snapshot.fingerprint(&metadata);
            self.record_resource(metadata, version);
            let filenames = face_files(&bytes, family)
                .map_err(|e| self.error("S306", format!("Google Fonts '{family}': {e}"), span))?;
            let mut faces = Vec::new();
            for filename in filenames {
                let mut path = url::Url::parse(&directory).expect("Google Fonts directory URL");
                path.path_segments_mut()
                    .expect("hierarchical Google Fonts URL")
                    .push(filename);
                let (bytes, _) = self.read_tracked_bytes(path.to_string(), span)?;
                faces.push(bytes);
            }
            return ebi_data::font::register_google_font_faces(&faces)
                .map_err(|e| self.error("S306", format!("Google Fonts '{family}': {e}"), span));
        }
        Ok(())
    }
}

fn face_files<'a>(metadata: &'a [u8], family: &str) -> Result<BTreeSet<&'a str>, &'static str> {
    let text = std::str::from_utf8(metadata).map_err(|_| "metadata is not UTF-8")?;
    let name = text.lines().find_map(|line| {
        line.strip_prefix("name: ")?
            .strip_prefix('"')?
            .strip_suffix('"')
    });
    if !name.is_some_and(|n| n.eq_ignore_ascii_case(family)) {
        return Err("catalog family does not match the requested name");
    }
    let mut files = BTreeSet::new();
    for block in text.split("\nfonts {").skip(1) {
        let Some(filename) = block
            .lines()
            .take_while(|line| *line != "}")
            .find_map(|line| {
                let (k, v) = line.trim().split_once(':')?;
                (k == "filename").then(|| v.trim().strip_prefix('"')?.strip_suffix('"'))?
            })
        else {
            continue;
        };
        if filename.is_empty()
            || filename.contains(['/', '\\', '%'])
            || !filename.ends_with(".ttf") && !filename.ends_with(".otf")
        {
            return Err("metadata contains an invalid font filename");
        }
        files.insert(filename);
    }
    if files.is_empty() {
        return Err("metadata has no TrueType or OpenType files");
    }
    Ok(files)
}
