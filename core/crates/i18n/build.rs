fn main() {
    // rust-i18n reads these files during macro expansion, outside rustc's dep-info.
    println!("cargo::rerun-if-changed=locales");
}
