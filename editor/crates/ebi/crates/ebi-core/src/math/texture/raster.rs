use super::*;
fn mode(has: impl Fn(&str) -> bool) -> Result<(), String> {
    if has("pixels") && has("fill") {
        return Err("Texture accepts either pixels= or fill=".into());
    }
    Ok(())
}
pub(super) fn check(args: &std::collections::BTreeMap<String, Type>) -> Result<(), String> {
    mode(|name| args.contains_key(name))
}
pub(super) fn cost(args: &Arguments) -> Result<Cost, String> {
    mode(|name| args.contains_key(name))?;
    let size = pair(crate::args::Args::new(args).req("size")?)?;
    let bytes = texture_bytes(size[0], size[1])?;
    let count = bytes / 4;
    if let Some(values) = args.get("pixels") {
        let length = values.list()?.len();
        if length != count {
            return Err(format!(
                "Texture size {}×{} requires exactly {count} colors in row-major order; pixels has {length}",
                size[0], size[1]
            ));
        }
    }
    Ok(Cost {
        work: count,
        bytes: checked_product(bytes, 2)?,
        output_bytes: bytes,
    })
}

pub(super) fn execute(args: &Arguments) -> Result<Value, String> {
    let [width, height] = pair(crate::args::Args::new(args).req("size")?)?;
    let bytes = texture_bytes(width, height)?;
    let mut pixels = Vec::with_capacity(bytes);
    if let Some(values) = args.get("pixels") {
        for (index, value) in values.list()?.iter().enumerate() {
            let Value::Color(color) = value else {
                return Err(format!("texture pixel {index} requires Color"));
            };
            pixels.extend(color.rgba8()?);
        }
    } else {
        let fill = color(args, "fill")?;
        for _ in 0..bytes / 4 {
            pixels.extend(fill);
        }
    }
    publish([width, height], pixels)
}
