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

    pub fn download_name(self) -> &'static str {
        match self {
            #[cfg(target_os = "macos")]
            Self::Blackmagic => "braw-macos-arm64",
            #[cfg(windows)]
            Self::Blackmagic => "braw-windows-x86_64",
            #[cfg(target_os = "macos")]
            Self::Red => "r3d-macos-arm64",
            #[cfg(windows)]
            Self::Red => "r3d-windows-x86_64",
            _ => self.extension(),
        }
    }

    #[cfg(any(target_os = "macos", windows))]
    pub fn bundled_worker(self) -> Option<PathBuf> {
        let executable = env::current_exe().ok()?;
        let directory = executable.parent()?;
        #[cfg(target_os = "macos")]
        if !directory.ends_with("Contents/MacOS") {
            return None;
        }
        #[cfg(windows)]
        if !directory.join("shrimply.exe").is_file()
            && !directory.join("shrimply-dev.exe").is_file()
        {
            return None;
        }
        let worker = match self {
            Self::Blackmagic => "shrimply-braw-worker",
            Self::Red => "shrimply-red-worker",
        };
        let worker = directory.join(format!("{worker}{}", env::consts::EXE_SUFFIX));
        worker.is_file().then_some(worker)
    }

    pub fn runtime(self) -> (&'static str, &'static str) {
        match self {
            Self::Blackmagic => ("BRAW_RUNTIME_DIR", "BlackmagicRawAPI"),
            Self::Red => ("R3DSDK_DIR", "RED"),
        }
    }

    pub fn directory(self) -> Option<PathBuf> {
        let data = env::var_os("XDG_DATA_HOME").map(PathBuf::from);
        #[cfg(target_os = "macos")]
        let data = data.or_else(|| {
            Some(PathBuf::from(env::var_os("HOME")?).join("Library/Application Support"))
        });
        #[cfg(windows)]
        let data = data.or_else(|| env::var_os("LOCALAPPDATA").map(PathBuf::from));
        let data = data?;
        data.is_absolute()
            .then(|| data.join("shrimply").join("codecs").join(self.extension()))
    }

    pub fn installed(self) -> bool {
        self.directory().is_some_and(|dir| self.has_runtime(&dir))
    }

    pub fn has_runtime(self, directory: &Path) -> bool {
        let adapter = super::provider_library(self.extension()).expect("known codec");
        let runtime_libraries = match self {
            #[cfg(target_os = "macos")]
            Self::Red => &["REDR3D.dylib", "REDDecoder.dylib"][..],
            #[cfg(target_os = "linux")]
            Self::Red => &["REDR3D-x64.so", "REDDecoder-x64.so"][..],
            #[cfg(windows)]
            Self::Red => &["REDR3D-x64.dll", "REDDecoder-x64.dll"][..],
            #[cfg(target_os = "macos")]
            Self::Blackmagic => &["BlackmagicRawAPI.framework/Versions/A/BlackmagicRawAPI"][..],
            #[cfg(target_os = "linux")]
            Self::Blackmagic => &["libBlackmagicRawAPI.so"][..],
            #[cfg(windows)]
            Self::Blackmagic => &["BlackmagicRawAPI.dll"][..],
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
    let base = env::var("SHRIMPLY_CODEC_PACKAGES").ok();
    #[cfg(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(windows, target_arch = "x86_64")
    ))]
    let base = base.or_else(|| {
        Codec::ALL
            .iter()
            .find_map(|codec| codec.bundled_worker())
            .map(|_| {
                "https://github.com/soirihiroka/shrimply/releases/download/nonfree-codecs-v1".into()
            })
    });
    base
}
