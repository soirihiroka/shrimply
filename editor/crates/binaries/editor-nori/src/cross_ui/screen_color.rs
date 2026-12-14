use panko::Color;
use shrimply_components_nori::color;
use std::sync::{LazyLock, Mutex};

#[cfg(target_os = "linux")]
pub fn pick_blocking() -> Result<[f64; 3], String> {
    use shrimply_local_ipc::portal;
    use std::collections::HashMap;
    use zbus::zvariant::Value;

    let response = shrimply_rpc::client_runtime()
        .map_err(|e| e.to_string())?
        .block_on(async {
            let proxy = portal::desktop("org.freedesktop.portal.Screenshot").await?;
            portal::request(&proxy, &mut None, "PickColor", |token| {
                ("", HashMap::from([("handle_token", Value::from(token))]))
            })
            .await
        })
        .map_err(|e| e.to_string())?;
    let value = response
        .ok_or("Color selection was cancelled")?
        .remove("color")
        .ok_or("The portal did not return a color")?;
    let (r, g, b) = <(f64, f64, f64)>::try_from(value).map_err(|e| e.to_string())?;
    Ok([r, g, b])
}

static RECENT: LazyLock<Mutex<Vec<Color<u8>>>> = LazyLock::new(|| {
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(text) =
        std::fs::read_to_string(shrimply_path_core::config_directory().join("recent-colors"))
    {
        return Mutex::new(
            text.lines()
                .filter_map(|line| color::parse_hex(line, true))
                .take(color::RECENT_LIMIT)
                .collect(),
        );
    }
    Mutex::default()
});

pub fn recent_colors() -> Vec<Color<u8>> {
    RECENT.lock().unwrap().clone()
}

pub fn remember_color(color: Color<u8>) {
    let mut colors = RECENT.lock().unwrap();
    color::remember_color(&mut colors, color);
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(error) = save(&colors) {
        tracing::warn!(%error, "could not save recent colors");
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn save(colors: &[Color<u8>]) -> std::io::Result<()> {
    use std::io::Write;
    let directory = shrimply_path_core::config_directory();
    std::fs::create_dir_all(&directory)?;
    let mut file = tempfile::NamedTempFile::new_in(&directory)?;
    for &color in colors {
        writeln!(file, "{}", color::color_hex(color, true))?;
    }
    file.persist(directory.join("recent-colors"))?;
    Ok(())
}
