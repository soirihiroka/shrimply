//! Resolve named font families through the official Google Fonts repository.
use super::*;
use std::collections::BTreeSet;

impl Runtime<'_, '_> {
    #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
    pub(super) fn prepare_default_sans(&mut self, span: Span) {
        if std::mem::replace(&mut self.default_sans_checked, true) {
            return;
        }
        let family = ebi_core::Font::DEFAULT_SANS_SERIF_FAMILY;
        if matches!(ebi_data::font::family_available(family), Ok(false)) {
            // Keep the system sans-serif available when an offline host cannot fetch Urbanist.
            let _ = self.load_google_family(family, span);
        }
    }

    #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
    pub(super) fn prepare_default_monospace(&mut self, span: Span) {
        if std::mem::replace(&mut self.default_monospace_checked, true) {
            return;
        }
        let family = ebi_core::Font::DEFAULT_MONOSPACE_FAMILY;
        if matches!(ebi_data::font::family_available(family), Ok(false)) {
            // Keep the system monospace available when an offline host cannot fetch JetBrains Mono.
            let _ = self.load_google_family(family, span);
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
                    continue;
                }
                Err(error) => return Err(self.error("S201", error, span)),
            };
            self.used_resources
                .entry(metadata.clone())
                .or_insert_with(|| (self.snapshot.fingerprint(&metadata), self.root_statement));
            let filenames = face_files(&bytes, family).map_err(|error| {
                self.error("S306", format!("Google Fonts '{family}': {error}"), span)
            })?;
            let mut faces = Vec::new();
            let mut remaining = self.limits.data.max_bytes;
            for filename in filenames {
                let mut path = url::Url::parse(&directory).expect("Google Fonts directory URL");
                path.path_segments_mut()
                    .expect("hierarchical Google Fonts URL")
                    .push(filename);
                let path = path.to_string();
                let bytes = self
                    .snapshot
                    .read(&path)
                    .map_err(|e| self.error("S201", e, span))?;
                remaining = remaining.checked_sub(bytes.len()).ok_or_else(|| {
                    self.error("S303", "Google font exceeds its byte budget", span)
                })?;
                self.used_resources
                    .entry(path.clone())
                    .or_insert_with(|| (self.snapshot.fingerprint(&path), self.root_statement));
                faces.push(bytes);
            }
            return ebi_data::font::register_font_faces(&faces).map_err(|error| {
                self.error("S306", format!("Google Fonts '{family}': {error}"), span)
            });
        }
        Ok(())
    }
}

fn face_files<'a>(metadata: &'a [u8], family: &str) -> Result<BTreeSet<&'a str>, &'static str> {
    const MAX_METADATA_BYTES: usize = 1024 * 1024;
    if metadata.len() > MAX_METADATA_BYTES {
        return Err("metadata exceeds its byte budget");
    }
    let text = std::str::from_utf8(metadata).map_err(|_| "metadata is not UTF-8")?;
    let name = text.lines().find_map(|line| {
        line.strip_prefix("name: ")?
            .strip_prefix('"')?
            .strip_suffix('"')
    });
    if !name.is_some_and(|name| name.eq_ignore_ascii_case(family)) {
        return Err("catalog family does not match the requested name");
    }
    let mut files = BTreeSet::new();
    for block in text.split("\nfonts {").skip(1) {
        let field = |name: &str| {
            block
                .lines()
                .take_while(|line| *line != "}")
                .find_map(|line| {
                    let (key, value) = line.trim().split_once(':')?;
                    (key == name).then(|| value.trim())
                })
        };
        let Some(filename) =
            field("filename").and_then(|value| value.strip_prefix('"')?.strip_suffix('"'))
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
