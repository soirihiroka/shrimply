use std::{env, path::Path, process::Command};

fn git(arguments: &[&str]) -> Option<String> {
    let output = Command::new("git").args(arguments).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn main() {
    for name in [
        "SHRIMPLY_RELEASE_CHANNEL",
        "SHRIMPLY_BUILD_GIT_HASH",
        "SHRIMPLY_BUILD_SOURCE_TIME",
        "GITHUB_SHA",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    for path in [
        Some("HEAD".to_owned()),
        Some("refs".to_owned()),
        Some("packed-refs".to_owned()),
        git(&["symbolic-ref", "-q", "HEAD"]),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(path) = git(&["rev-parse", "--git-path", &path])
            && let Ok(path) = Path::new(&path).canonicalize()
        {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
    let hash = env::var("SHRIMPLY_BUILD_GIT_HASH")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| git(&["rev-parse", "HEAD"]))
        .or_else(|| env::var("GITHUB_SHA").ok());
    let channel = env::var("SHRIMPLY_RELEASE_CHANNEL")
        .ok()
        .filter(|value| !value.is_empty());
    if let Some(channel) = &channel {
        assert!(
            matches!(channel.as_str(), "tumbleweed" | "dev"),
            "Unsupported release channel: {channel}"
        );
        println!("cargo:rustc-env=SHRIMPLY_RELEASE_CHANNEL={channel}");
    }
    assert!(
        channel.is_none() || hash.is_some(),
        "Release channel builds require a Git commit"
    );
    if let Some(hash) = hash {
        let hash = hash.strip_suffix("-dirty").unwrap_or(&hash);
        assert!(
            hash.len() == 40 && hash.bytes().all(|value| value.is_ascii_hexdigit()),
            "Build Git hash must be a full commit SHA"
        );
        println!("cargo:rustc-env=SHRIMPLY_BUILD_GIT_HASH={hash}");
        if let Some(channel) = &channel {
            let version = env!("CARGO_PKG_VERSION");
            println!(
                "cargo:rustc-env=SHRIMPLY_RELEASE_VERSION={channel}-{version}-({})",
                &hash[..7]
            );
        }
        let time = env::var("SHRIMPLY_BUILD_SOURCE_TIME")
            .ok()
            .filter(|time| time.parse::<u64>().is_ok())
            .or_else(|| git(&["show", "-s", "--format=%ct", hash]));
        if let Some(time) = time {
            println!("cargo:rustc-env=SHRIMPLY_BUILD_SOURCE_TIME={time}");
        }
    }
}
