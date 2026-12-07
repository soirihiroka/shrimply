use ika_image::codecs::{MAX_PIXELS, RASTER_EXTENSIONS, decode, probe_extension};
use std::{fs, path::Path};

fn verify(bytes: &[u8], extension: &str) {
    assert!(RASTER_EXTENSIONS.contains(&extension));
    assert_eq!(probe_extension(bytes).unwrap(), Some(extension));
    let image = decode(bytes, MAX_PIXELS).unwrap().unwrap();
    assert!(image.size().into_iter().all(|side| side > 0));
    println!("{extension} {:?}", image.size());
}

fn main() {
    let directory = std::env::args_os().nth(1).unwrap();
    let directory = Path::new(&directory);
    for extension in [
        "avif", "bmp", "dds", "exr", "ff", "gif", "hdr", "heic", "ico", "jpg", "jxl", "pam", "png",
        "ppm", "tga", "tiff", "webp",
    ] {
        let bytes = fs::read(directory.join(format!("sample.{extension}"))).unwrap();
        verify(&bytes, extension);
    }
    for extension in ["gif", "png", "webp"] {
        let bytes = fs::read(directory.join(format!("sample.animated.{extension}"))).unwrap();
        verify(&bytes, extension);
    }
    let mut cursor = fs::read(directory.join("sample.ico")).unwrap();
    cursor[2] = 2;
    verify(&cursor, "cur");
    let mut legacy_tga = vec![0; 21];
    legacy_tga[2] = 2;
    legacy_tga[12] = 1;
    legacy_tga[14] = 1;
    legacy_tga[16] = 24;
    verify(&legacy_tga, "tga");
    assert!(probe_extension(b"GIF89a").is_err());
    assert_eq!(probe_extension(b"<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap(), None);
}
