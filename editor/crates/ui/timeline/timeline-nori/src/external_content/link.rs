use super::{OwnedFile, Path, PathBuf, fs};
use shrimply_resource_pipeline::process::ProcessContext;
use std::{
    process::{Command, Stdio},
    time::Duration,
};
use url::Url;

#[derive(Clone)]
enum Method {
    YtDlp,
    Pixabay,
    Direct,
}

#[derive(Clone)]
pub struct MediaLink {
    url: Url,
    source: Url,
    method: Method,
}

impl MediaLink {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.contains(char::is_whitespace) || text.contains('\\') {
            return None;
        }
        let url = Url::parse(text).ok()?;
        if !matches!(url.scheme(), "http" | "https")
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        let host = url.host_str()?;
        let host = host.strip_prefix("www.").unwrap_or(host);
        let method = match host {
            "youtube.com"
            | "m.youtube.com"
            | "music.youtube.com"
            | "youtu.be"
            | "youtube-nocookie.com"
            | "twitter.com"
            | "mobile.twitter.com"
            | "x.com"
            | "mobile.x.com" => Method::YtDlp,
            "pixabay.com" if !url.path().starts_with("/get/") => Method::Pixabay,
            "cdn.pixabay.com" | "pixabay.com" => Method::Direct,
            _ => return None,
        };
        // The watch ID is part of the public address. Never persist share tokens.
        let mut source = url.clone();
        source.set_query(None);
        source.set_fragment(None);
        if host.ends_with("youtube.com")
            && url.path().trim_end_matches('/') == "/watch"
            && let Some((_, id)) = url.query_pairs().find(|(key, _)| key == "v")
        {
            source.query_pairs_mut().append_pair("v", &id);
        }
        Some(Self {
            url,
            source,
            method,
        })
    }

    pub fn source(&self) -> &str {
        self.source.as_str()
    }

    pub fn uses_browser(&self) -> bool {
        matches!(self.method, Method::Pixabay)
    }

    pub(crate) async fn download(
        self,
        directory: PathBuf,
        binary: String,
        ctx: ProcessContext,
    ) -> Result<OwnedFile, String> {
        tokio::fs::create_dir_all(&directory)
            .await
            .map_err(|e| e.to_string())?;
        let target = directory.join(uuid::Uuid::new_v4().to_string());
        if let Method::Direct = self.method {
            let path = media_path(&target, Path::new(self.url.path()))?;
            let output = tokio::fs::File::create_new(&path)
                .await
                .map_err(|e| e.to_string())?;
            let file = OwnedFile::new(path);
            shrimply_asset::remote::copy_once(self.url.as_str(), output).await?;
            return Ok(file);
        }
        tokio::task::spawn_blocking(move || {
            let temp = tempfile::tempdir_in(&directory).map_err(|e| e.to_string())?;
            let path = if self.uses_browser() {
                shrimply_browser_core::download(
                    self.url.as_str(),
                    temp.path(),
                    || ctx.is_cancelled(),
                    |url| {
                        Self::parse(url.strip_prefix("blob:").unwrap_or(url)).is_some_and(|link| {
                            matches!(link.method, Method::Pixabay | Method::Direct)
                        })
                    },
                )?
            } else {
                yt_dlp(&binary, self.url.as_str(), temp.path(), &ctx)?
            };
            let destination = media_path(&target, &path)?;
            fs::rename(path, &destination).map_err(|e| format!("Could not save media: {e}"))?;
            Ok(OwnedFile::new(destination))
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

fn media_path(target: &Path, source: &Path) -> Result<PathBuf, String> {
    use crate::import::{FileKind, VisualMediaKind as Visual, file_kind};
    let path = target.with_extension(source.extension().ok_or("Missing media extension")?);
    match file_kind(&path) {
        Some(
            FileKind::Audio
            | FileKind::Visual(Visual::Video | Visual::Image | Visual::Gif | Visual::Svg),
        ) => Ok(path),
        _ => Err("Choose an image, video or audio file".into()),
    }
}

fn yt_dlp(
    binary: &str,
    url: &str,
    directory: &Path,
    ctx: &ProcessContext,
) -> Result<PathBuf, String> {
    let binary = if binary.is_empty() { "yt-dlp" } else { binary };
    let mut command = if cfg!(target_os = "linux") && std::env::var_os("FLATPAK_ID").is_some() {
        let mut command = Command::new("flatpak-spawn");
        command.args(["--host", "--watch-bus", "--", binary]);
        command
    } else {
        Command::new(binary)
    };
    let log = directory.join("stderr");
    command
        .args([
            "--ignore-config",
            "--no-plugin-dirs",
            "--no-playlist",
            "--playlist-items",
            "1",
            "--use-extractors",
            "youtube,twitter",
            "--match-filters",
            "!is_live",
            "--js-runtimes",
            "node",
            "--no-progress",
            "--no-color",
            "--format-sort",
            "ext:mp4:m4a",
            "--merge-output-format",
            "mp4",
            "--remux-video",
            "mp4",
            "--output",
            "clip.%(ext)s",
            "--paths",
        ])
        .arg(directory)
        .args(["--", url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(fs::File::create(&log).map_err(|e| e.to_string())?);
    let mut child = shrimply_trust_core::Child::spawn(&mut command, None)
        .map_err(|e| format!("Could not start yt-dlp. Install it or set its path in Settings → Integrations → yt-dlp. {e}"))?;
    let status = loop {
        if ctx.is_cancelled() {
            return Err("Media import was cancelled".into());
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let clip = directory.join("clip.mp4");
    if !status.success() || !clip.is_file() {
        let errors = fs::read_to_string(log).unwrap_or_default();
        let reason = errors
            .lines()
            .last()
            .unwrap_or("No downloadable video found.");
        return Err(format!(
            "{reason} Check Settings → Integrations → yt-dlp, update yt-dlp and make sure FFmpeg is installed."
        ));
    }
    Ok(clip)
}
