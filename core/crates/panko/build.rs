use std::env;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

fn rgb24(value: &toml::Value, key: &str) -> u32 {
    let raw = value
        .as_integer()
        .unwrap_or_else(|| panic!("{key}: expected 0xRRGGBB integer"));
    u32::try_from(raw)
        .ok()
        .filter(|&rgb| rgb <= 0xff_ffff)
        .unwrap_or_else(|| panic!("{key}: RGB value out of range: {raw}"))
}

fn channels(rgb: u32) -> [u8; 3] {
    let [_, r, g, b] = rgb.to_be_bytes();
    [r, g, b]
}

fn read_toml(path: &str) -> toml::Table {
    println!("cargo:rerun-if-changed={path}");
    let src = fs::read_to_string(path).unwrap_or_else(|err| panic!("failed to read {path}: {err}"));
    toml::from_str::<toml::Table>(&src)
        .unwrap_or_else(|err| panic!("failed to parse {path}: {err}"))
}

fn sorted_entries(table: &toml::Table) -> Vec<(&str, &toml::Value)> {
    let mut entries: Vec<_> = table.iter().map(|(k, v)| (k.as_str(), v)).collect();
    entries.sort_unstable_by_key(|&(key, _)| key);
    entries
}

fn generate_css_names(out_dir: &Path) {
    let table = read_toml("src/css/names.toml");
    let singles = table
        .get("singles")
        .and_then(toml::Value::as_table)
        .expect("src/css/names.toml: missing [singles] table");
    let shades = table
        .get("shades")
        .and_then(toml::Value::as_table)
        .expect("src/css/names.toml: missing [shades] table");

    let mut out = String::from("pub(super) const SINGLES: &[(&str, u32)] = &[\n");
    for (name, value) in sorted_entries(singles) {
        let rgb = rgb24(value, name);
        writeln!(out, "    ({name:?}, 0x{rgb:06x}),").unwrap();
    }
    out.push_str("];\n\npub(super) const SHADES: &[(&str, [u32; 5])] = &[\n");
    for (name, value) in sorted_entries(shades) {
        let arr = value
            .as_array()
            .filter(|arr| arr.len() == 5)
            .unwrap_or_else(|| panic!("{name}: expected 5-element RGB array"));
        let c: [u32; 5] = std::array::from_fn(|i| rgb24(&arr[i], name));
        writeln!(
            out,
            "    ({name:?}, [0x{:06x}, 0x{:06x}, 0x{:06x}, 0x{:06x}, 0x{:06x}]),",
            c[0], c[1], c[2], c[3], c[4]
        )
        .unwrap();
    }
    out.push_str("];\n");
    fs::write(out_dir.join("css_names.rs"), out).expect("failed to write css_names.rs");
}

fn generate_adw(out_dir: &Path) {
    let table = read_toml("src/adw.toml");
    let entries = sorted_entries(&table);

    let mut out = String::from("impl crate::Color<f32> {\n");
    for &(name, value) in &entries {
        assert!(
            !name.is_empty()
                && !name.as_bytes()[0].is_ascii_digit()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_'),
            "{name}: invalid constant identifier"
        );
        let (rgb, alpha) = match value {
            toml::Value::Integer(_) => (rgb24(value, name), None),
            toml::Value::Array(items) if items.len() == 2 => {
                let alpha = items[1]
                    .as_float()
                    .unwrap_or_else(|| panic!("{name}: expected float alpha"));
                assert!(
                    alpha.is_finite() && (0.0..=1.0).contains(&alpha),
                    "{name}: alpha out of range: {alpha}"
                );
                (rgb24(&items[0], name), Some(alpha as f32))
            }
            _ => panic!("{name}: expected 0xRRGGBB integer or [0xRRGGBB, alpha] array"),
        };
        let [r, g, b] = channels(rgb);
        match alpha {
            None => writeln!(
                out,
                "    pub const {name}: Self = Self::from_rgb8(0x{r:02x}, 0x{g:02x}, 0x{b:02x});"
            )
            .unwrap(),
            Some(alpha) => writeln!(
                out,
                "    pub const {name}: Self = Self::from_rgb8_alpha(0x{r:02x}, 0x{g:02x}, 0x{b:02x}, {alpha:?}_f32);"
            )
            .unwrap(),
        }
    }
    out.push_str("    pub const ADWAITA: &'static [(&'static str, Self)] = &[\n");
    for &(name, _) in &entries {
        writeln!(out, "        ({name:?}, Self::{name}),").unwrap();
    }
    out.push_str("    ];\n}\n");
    fs::write(out_dir.join("adw.rs"), out).expect("failed to write adw.rs");
}

fn generate_code_themes(out_dir: &Path) {
    let table = read_toml("src/code_themes.toml");
    let themes = table["theme"]
        .as_array()
        .expect("expected [[theme]] entries");
    let mut choices = String::from(
        r#"crate::choices::choices!(CodeTheme {
        #[default] Auto => "auto", "Auto",
"#,
    );
    let mut palettes = String::new();
    let mut ids = std::collections::HashSet::from(["auto"]);
    for theme in themes {
        let id = theme["id"].as_str().expect("expected theme id");
        let label = theme["label"].as_str().expect("expected theme label");
        let variant = label.replace(' ', "");
        assert!(
            variant.starts_with(|c: char| c.is_ascii_uppercase())
                && variant.bytes().all(|c| c.is_ascii_alphanumeric()),
            "invalid theme label {label}"
        );
        assert!(
            !id.is_empty()
                && id
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
                && ids.insert(id),
            "invalid or duplicate theme id {id}"
        );
        let fg = channels(rgb24(&theme["fg"], id));
        let bg = channels(rgb24(&theme["bg"], id));
        let colors = theme["ansi"]
            .as_array()
            .filter(|a| a.len() == 16)
            .unwrap_or_else(|| panic!("{id}: expected 16 ANSI colors"));
        let ansi: [[u8; 3]; 16] = std::array::from_fn(|i| channels(rgb24(&colors[i], id)));
        writeln!(choices, "{variant} => {id:?}, {label:?},").unwrap();
        writeln!(
            palettes,
            "CodeTheme::{variant} => Self {{ fg: {fg:?}, bg: {bg:?}, ansi: {ansi:?} }},"
        )
        .unwrap();
    }
    let source = format!(
        "{choices}}});
        impl CodePalette {{
            pub const fn for_theme(theme: CodeTheme) -> Self {{
                match theme {{
                    CodeTheme::Auto => Self::for_theme(CodeTheme::Asciinema),
                    {palettes}
                }}
            }}
        }}"
    );
    fs::write(out_dir.join("code_themes.rs"), source).expect("failed to write code_themes.rs");
}

fn main() {
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR not set"));
    generate_css_names(&out_dir);
    generate_adw(&out_dir);
    generate_code_themes(&out_dir);
}
