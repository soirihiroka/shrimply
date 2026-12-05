use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Codec {
    Blackmagic,
    Red,
}

impl Codec {
    pub const ALL: [Self; 2] = [Self::Blackmagic, Self::Red];

    pub fn for_extension(extension: &str) -> Option<Self> {
        match extension {
            "braw" => Some(Self::Blackmagic),
            "r3d" | "r3d-cuda" => Some(Self::Red),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Blackmagic => "braw",
            Self::Red => "r3d",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Blackmagic => "Blackmagic RAW",
            Self::Red => "RED R3D",
        }
    }

    pub fn runtime(self) -> (&'static str, &'static str) {
        match self {
            Self::Blackmagic => ("BRAW_RUNTIME_DIR", "BlackmagicRawAPI"),
            Self::Red => ("R3DSDK_DIR", "RED"),
        }
    }

    pub fn directory(self) -> Option<PathBuf> {
        let data = PathBuf::from(env::var_os("XDG_DATA_HOME")?);
        data.is_absolute()
            .then(|| data.join("shrimply").join("codecs").join(self.extension()))
    }

    pub fn installed(self) -> bool {
        self.directory().is_some_and(|dir| self.has_runtime(&dir))
    }

    pub fn has_runtime(self, directory: &Path) -> bool {
        let adapter = super::provider_library(self.extension()).expect("known codec");
        let runtime_libraries = match self {
            Self::Blackmagic => &["libBlackmagicRawAPI.so"][..],
            Self::Red => &["REDR3D-x64.so", "REDDecoder-x64.so"][..],
        };
        let runtime = directory.join(self.runtime().1);
        directory.join(adapter).is_file()
            && runtime_libraries
                .iter()
                .all(|library| runtime.join(library).is_file())
    }

    pub fn enabled(self) -> bool {
        self.directory()
            .is_some_and(|dir| dir.join("enabled").is_file())
    }

    pub fn set_enabled(self, enabled: bool) -> io::Result<()> {
        let directory = self
            .directory()
            .ok_or_else(|| io::Error::other("Codec installation directory is unavailable"))?;
        let marker = directory.join("enabled");
        if enabled {
            fs::write(marker, [])
        } else {
            match fs::remove_file(marker) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            }
        }
    }
}

pub fn remote() -> Option<String> {
    env::var("SHRIMPLY_CODEC_PACKAGES").ok()
}
