use nori_input as input;
use std::{env, fs, path::PathBuf, process::Command};

#[path = "src/app/shortcuts/overlay.rs"]
mod overlay;

fn main() {
    println!("cargo:rerun-if-changed=shortcuts");
    for (name, source) in overlay::PRESETS {
        overlay::decode(source).unwrap_or_else(|error| panic!("{name}: {error}"));
    }
    embed_windows_icon();
}

fn embed_windows_icon() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-env-changed=SHRIMPLY_RELEASE_CHANNEL");
    let dev = env::var("SHRIMPLY_RELEASE_CHANNEL").as_deref() == Ok("dev");
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let icon = manifest_dir
        .ancestors()
        .nth(4)
        .expect("workspace root")
        .join("packaging")
        .join("windows")
        .join(if dev {
            "shrimply-dev.ico"
        } else {
            "shrimply.ico"
        });
    println!("cargo:rerun-if-changed={}", icon.display());
    assert!(icon.is_file(), "missing Windows icon {}", icon.display());

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("out dir"));
    let rc_path = out_dir.join("shrimply-icon.rc");
    let res_path = out_dir.join("shrimply-icon.res");
    let escaped = icon
        .to_str()
        .expect("UTF-8 icon path")
        .replace('\\', "\\\\");
    fs::write(&rc_path, format!("1 ICON \"{escaped}\"\n")).expect("write Windows icon resource");

    let status = Command::new("rc.exe")
        .args(["/nologo", "/fo"])
        .arg(&res_path)
        .arg(&rc_path)
        .status()
        .expect("run rc.exe for Windows application icon");
    assert!(status.success(), "rc.exe failed with {status}");
    println!(
        "cargo:rustc-link-arg-bin=shrimply-nori={}",
        res_path.display()
    );
}
