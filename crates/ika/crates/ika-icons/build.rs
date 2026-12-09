use std::collections::HashSet;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn collect_icons(dir: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut entries = fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("read icon directory {}: {error}", dir.display()))
        .map(|entry| entry.expect("read icon entry"))
        .collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
        let file_type = entry.file_type().expect("read icon file type");
        let path = entry.path();
        if file_type.is_dir() {
            collect_icons(&path, extension, out);
        } else if (file_type.is_file() || file_type.is_symlink())
            && path.extension().is_some_and(|actual| actual == extension)
        {
            out.push(path);
        }
    }
}

fn catalog(
    generated: &mut String,
    repo_root: &Path,
    extension: &str,
    dirs: &[(PathBuf, bool, &str)],
) {
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for (dir, strict, suffix) in dirs {
        let mut paths = Vec::new();
        collect_icons(dir, extension, &mut paths);
        for path in paths {
            let stem = path
                .file_stem()
                .and_then(|name| name.to_str())
                .expect("icon filename must be UTF-8");
            let name = format!("{stem}{suffix}");
            if !seen.insert(name.clone()) {
                assert!(!strict, "duplicate custom icon {name}");
                continue;
            }
            let contents = fs::read(&path)
                .unwrap_or_else(|error| panic!("read icon {}: {error}", path.display()));
            // Git can check out a symbolic link as a file containing its target name.
            let source = if let Ok(contents) = std::str::from_utf8(&contents)
                && let target_name = Path::new(contents.trim())
                && target_name
                    .extension()
                    .is_some_and(|actual| actual == extension)
                && target_name.components().count() == 1
            {
                let target = path.with_file_name(target_name);
                assert!(
                    target != path && target.is_file(),
                    "invalid icon alias {}",
                    path.display()
                );
                target
            } else {
                path
            };
            let relative = source
                .strip_prefix(repo_root)
                .expect("icon inside repo root")
                .to_str()
                .expect("UTF-8 icon path")
                .replace('\\', "/");
            entries.push((name, relative));
        }
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));

    let (constant, kind, include) = match extension {
        "svg" => ("ALL", "&str", "include_str"),
        "png" => ("ALL_PNG", "&[u8]", "include_bytes"),
        _ => unreachable!("unsupported icon format {extension}"),
    };
    writeln!(generated, "pub const {constant}: &[(&str, {kind})] = &[").unwrap();
    for (name, relative) in entries {
        writeln!(
            generated,
            "    ({name:?}, {include}!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../../../../{relative}\"))),"
        ).unwrap();
    }
    generated.push_str("];\n");
}

fn main() {
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let repo_root = manifest_dir.join("../../../..");
    let adwaita_dir = repo_root.join("external/adwaita-icon-theme/Adwaita");
    let devkit_dir = repo_root.join("external/icon-development-kit/icons");
    assert!(
        adwaita_dir.is_dir(),
        "Missing Adwaita icons at {}. Run git submodule update --init external/adwaita-icon-theme.",
        adwaita_dir.display()
    );
    assert!(
        devkit_dir.is_dir(),
        "Missing Icon Development Kit icons at {}. Run git submodule update --init external/icon-development-kit.",
        devkit_dir.display()
    );

    let mut generated = String::new();
    catalog(
        &mut generated,
        &repo_root,
        "svg",
        &[
            (adwaita_dir.join("symbolic"), false, ""),
            (adwaita_dir.join("scalable"), false, ""),
            (devkit_dir, false, "-symbolic"),
            (repo_root.join("external/libpanel-icons"), false, ""),
            (repo_root.join("assets/icons"), true, ""),
        ],
    );
    catalog(
        &mut generated,
        &repo_root,
        "png",
        &[(adwaita_dir.join("16x16"), false, "")],
    );

    let output = PathBuf::from(env::var_os("OUT_DIR").expect("build output directory"));
    fs::write(output.join("icons.rs"), generated).expect("write icon catalog");
}
