//! Install a standalone executable from a pinned npm tarball, without running package scripts.
use flate2::read::GzDecoder;
use shrimply_resource_pipeline::fingerprint;
use std::{
    fs,
    io::{self, Read, Seek},
    path::Path,
    time::Duration,
};

pub struct Binary {
    pub package: &'static str,
    pub version: &'static str,
    pub archive_bytes: u64,
    pub sha256: &'static str,
}

impl Binary {
    /// Only copy the named regular file. No archive path is ever used as a destination.
    pub fn install(&self, destination: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let directory = destination
            .parent()
            .ok_or("Missing npm install directory")?;
        let member =
            Path::new("package").join(destination.file_name().ok_or("Missing executable name")?);
        fs::create_dir_all(directory)?;
        let package = self.package;
        let name = package.rsplit('/').next().unwrap();
        let url = format!(
            "https://registry.npmjs.org/{package}/-/{name}-{}.tgz",
            self.version
        );
        let response = reqwest::blocking::Client::builder()
            .https_only(true)
            .timeout(Duration::from_secs(10 * 60))
            .build()?
            .get(url)
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(reqwest::Error::without_url)?;
        let mut archive = tempfile::tempfile_in(directory)?;
        let (size, digest) =
            fingerprint::copy(response.take(self.archive_bytes + 1), &mut archive)?;
        if size != self.archive_bytes || digest != self.sha256 {
            return Err("Archive checksum mismatch".into());
        }
        archive.rewind()?;
        for entry in tar::Archive::new(GzDecoder::new(archive)).entries()? {
            let mut entry = entry?;
            if entry.path()?.as_ref() != member || !entry.header().entry_type().is_file() {
                continue;
            }
            let mut file = tempfile::NamedTempFile::new_in(directory)?;
            if io::copy(&mut entry, &mut file)? != entry.size() || entry.size() == 0 {
                return Err(format!("Incomplete executable in {package}").into());
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.as_file()
                    .set_permissions(fs::Permissions::from_mode(0o700))?;
            }
            file.persist(destination)?;
            return Ok(());
        }
        Err(format!("{} is missing from {package}", member.display()).into())
    }
}
