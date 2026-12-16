//! Field plots share one quantitative color scale and their data axes.
use super::*;
use math::{
    chart::{
        coordinates,
        field::{Bins, ColorScale, Normalization, Palette, Raster, bilinear},
    },
    texture::Texture,
};

pub(super) fn scale_type() -> Type {
    Type::record([
        ("domain", Type::vec(Type::number(), 2)),
        ("palette", Palette::ty()),
        ("normalization", Normalization::ty()),
    ])
}

pub(super) fn register(out: &mut Vec<Builtin>, common: &[Parameter]) {
    let num = Type::number();
    let pair = || Type::vec(num.clone(), 2);
    let matrix = || Type::list(Type::list(num.clone()));
    let scales = || params!["x_scale": super::scale_type(), "y_scale": super::scale_type(), "color_scale": scale_type(), ..common.iter().filter(|p| p.name != "fill").cloned()];
    let bins = || params!["data": point_rows(), "bins": pair(), ..scales()];
    register_builtins! { out;
        pure "ColorScale"("domain": pair(), ?"palette": Palette::ty(), ?"normalization": Normalization::ty())
            -> scale_type(), evaluate, "Map an increasing numeric domain onto a continuous palette, clamping at the endpoints.";
        pure "color_value"("scale": scale_type(), "value": num.clone())
            -> Type::Color, evaluate, "Sample a ColorScale at a data value.";
        pure "ColorBar"("color_scale": scale_type(), ..common.iter().cloned(), ?"length": Type::length(), ?"thickness": Type::length(), ?"vertical": Type::Bool, ?"font": Type::Font, ?"font_size": Type::length(), ?"tick_count": num.clone(), ?"show_labels": Type::Bool, ?"title": Type::String)
            -> Type::Element, evaluate, "Draw a labeled color scale, vertical by default.";
        pure "Heatmap"("data": matrix(), ..scales())
            -> Type::Element, evaluate, "Draw a rectangular matrix of values as colored cells in increasing data order.";
        pure "ContourPlot"("data": matrix(), "levels": Type::list(num.clone()), ..scales(), ?"filled": Type::Bool, ?"stroke_width": Type::length())
            -> Type::Element, evaluate, "Draw contour lines or filled intervals of a regular grid of vertex values.";
        pure "Histogram2D"(..bins())
            -> Type::Element, evaluate, "Count (x,y) observations in rectangular bins across the scale domains.";
        pure "Hexbin"(..bins())
            -> Type::Element, evaluate, "Count (x,y) observations in hexagonal bins across the scale domains.";
    }
}

fn evaluate(
    name: &str,
    args: &OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    match name {
        "ColorScale" => {
            let result = Value::record([
                ("domain", a.req("domain")?.clone()),
                (
                    "palette",
                    Value::String(a.str_or("palette", "viridis")?.into()),
                ),
                (
                    "normalization",
                    Value::String(a.str_or("normalization", "linear")?.into()),
                ),
            ]);
            ColorScale::parse(&result)?;
            return Ok(result);
        }
        "color_value" => {
            return Ok(Value::Color(
                ColorScale::parse(a.req("scale")?)?.color(a.f64("value")?)?,
            ));
        }
        _ => {}
    }
    let mut chart = Chart::new(name, args, &context)?;
    let colors = ColorScale::parse(a.req("color_scale")?)?;
    if name == "ColorBar" {
        color_bar(&mut chart, a, colors, &mut context)?;
        return chart.finish();
    }
    let axes = [
        parse_scale(a.req("x_scale")?)?,
        parse_scale(a.req("y_scale")?)?,
    ];
    let ranges = axes.map(|axis| axis.range);
    let rows = a.list("data")?;
    let histogram = matches!(name, "Histogram2D" | "Hexbin");
    let size = if histogram {
        let pair = a.list("bins")?;
        if pair.len() != 2 {
            return Err("bins requires [columns, rows]".into());
        }
        [pair[0].number()?.usize()?, pair[1].number()?.usize()?]
    } else {
        [
            rows.front()
                .ok_or("field requires at least one row")?
                .list()?
                .len(),
            rows.len(),
        ]
    };
    let bins = Bins {
        size,
        hex: name == "Hexbin",
    };
    let raster = Raster::new(ranges, bins)?;
    let count = bins.count();
    if count.max(rows.len()) > context.limits.data.max_values {
        return Err("field exceeds the host value limit; reduce bins or samples".into());
    }
    if count > context.limits.data.max_bytes / size_of::<f64>() {
        return Err("field data exceeds the host byte budget".into());
    }
    context.charge_work(count.saturating_add(rows.len()))?;
    let data = if histogram {
        let [xs, ys] = axes.map(|axis| LinearScale {
            range: [0., 1.],
            ..axis
        });
        let mut counts = vec![0.; count];
        for row in rows.iter().enumerate() {
            let [x, y] = plots::row(row)?;
            counts[bins.index([xs.map(x)?, ys.map(y)?])] += 1.;
        }
        counts
    } else {
        let mut data = Vec::with_capacity(count);
        for row in rows {
            let row = row.list()?;
            if row.len() != size[0] {
                return Err(format!("{name} needs equally sized rows"));
            }
            for value in row {
                data.push(math::to_f64(value.number()?.value)?);
            }
        }
        data
    };
    if name == "ContourPlot" {
        contours(&mut chart, &mut context, &raster, colors, &data, size)?;
    } else {
        check_raster(&mut context, &raster)?;
        let pixels = data
            .into_iter()
            .map(|v| colors.rgba(v))
            .collect::<Result<Vec<_>, _>>()?;
        let texture = raster.texture(|pos| pixels[bins.index(pos)])?;
        image(&mut chart, ranges, texture)?;
    }
    chart.finish()
}

fn check_raster(context: &mut Context<'_>, raster: &Raster) -> Result<(), String> {
    let [width, height] = raster.size;
    if width * height * 2 * size_of::<[u8; 4]>() > context.limits.data.max_bytes {
        return Err("field texture exceeds the host byte budget".into());
    }
    context.charge_work(width * height)
}

fn image(
    chart: &mut Chart<'_>,
    [[left, right], [top, bottom]]: [[f64; 2]; 2],
    texture: Texture,
) -> Result<(), String> {
    chart.shape(
        "Image",
        "field",
        [(
            "position",
            vec2((left + right) * 0.5, (top + bottom) * 0.5)?,
        )],
        Some(Geometry::Media {
            asset: Arc::new(media::Asset::from_texture(Arc::new(texture))),
            width: pos_frac((right - left).abs(), "field width")?,
            height: pos_frac((bottom - top).abs(), "field height")?,
            fit: media::Fit::Fill,
            part: None,
        }),
    )
}

fn contours(
    chart: &mut Chart<'_>,
    context: &mut Context<'_>,
    raster: &Raster,
    colors: ColorScale,
    data: &[f64],
    size: [usize; 2],
) -> Result<(), String> {
    let a = Args::new(chart.args);
    if size.contains(&1) {
        return Err("ContourPlot needs at least two rows and two columns".into());
    }
    let count = a.list("levels")?.len();
    if !(1..=plot::MAX_BINS).contains(&count) {
        return Err(format!(
            "ContourPlot requires between 1 and {} levels",
            plot::MAX_BINS
        ));
    }
    context.charge_work(count)?;
    let levels = f64_list(a.req("levels")?)?;
    if levels.windows(2).any(|w| w[0] >= w[1]) {
        return Err("contour levels must be strictly increasing".into());
    }
    if a.bool_or("filled", false)? {
        if a.opt("stroke_width").is_some() {
            return Err("filled contours do not take stroke_width".into());
        }
        check_raster(context, raster)?;
        context.charge_work(raster.size[0] * raster.size[1] * count.ilog2() as usize)?;
        let mut bands = Vec::with_capacity(count + 1);
        // Interpolate in palette coordinates so log bands use geometric means.
        let mut prior = 0.;
        for boundary in levels.iter().copied().chain([colors.axis.domain.ends[1]]) {
            let next = colors.normalize(boundary)?;
            bands.push(colors.sample(next.midpoint(prior)));
            prior = next;
        }
        let texture = raster.texture(|pos| {
            let value = bilinear(data, size, pos);
            bands[levels.partition_point(|&v| v <= value)]
        })?;
        return image(chart, raster.ranges, texture);
    }
    let width = a.positive_f64("stroke_width", 1.)?;
    // Marching squares emits at most two segments per cell per level.
    if (size[0] - 1) * (size[1] - 1)
        > context.limits.data.max_bytes / (2 * size_of::<[[f64; 2]; 2]>())
    {
        return Err("contour segments exceed the host byte budget".into());
    }
    context.charge_work(count.saturating_mul(data.len()))?;
    let samples = |i: usize| {
        let [a, b] = raster.ranges[i];
        (0..size[i])
            .map(|k| a + (b - a) * (k as f64 / (size[i] - 1) as f64))
            .collect::<Vec<_>>()
    };
    let (xs, ys) = (samples(0), samples(1));
    for (index, level) in levels.into_iter().enumerate() {
        let color = Value::Color(colors.color(level)?);
        for (i, [a, b]) in coordinates::contour(&xs, &ys, data, level)
            .into_iter()
            .enumerate()
        {
            chart.line(&format!("level/{index}/{i}"), a, b, &color, width, 1.)?;
        }
    }
    Ok(())
}

fn color_bar(
    chart: &mut Chart<'_>,
    a: Args<'_>,
    colors: ColorScale,
    context: &mut Context<'_>,
) -> Result<(), String> {
    let vertical = a.bool_or("vertical", true)?;
    let thickness = a.positive_f64("thickness", 12.)?;
    let half = a.positive_f64("length", 180.)? / 2.;
    let (dir, range, ranges) = if vertical {
        (
            PlotAxis::Vertical,
            [half, -half],
            [[-thickness, 0.], [half, -half]],
        )
    } else {
        (
            PlotAxis::Horizontal,
            [-half, half],
            [[-half, half], [-thickness, 0.]],
        )
    };
    let raster = Raster::new(
        ranges,
        Bins {
            size: [1, 1],
            hex: false,
        },
    )?;
    check_raster(context, &raster)?;
    image(
        chart,
        ranges,
        raster.texture(|pos| colors.sample(pos[usize::from(vertical)]))?,
    )?;
    let count = a.usize_in("tick_count", 2, 100, 3)?;
    let scale = LinearScale {
        domain: [0., 1.],
        range,
        clamp: false,
    };
    let values = coordinates::Domain::new(&scale.domain)?.samples(count - 1)?;
    let labels = values
        .iter()
        .map(|&t| {
            let value = colors.axis.value(t)?;
            Ok(Value::String(number_label(value, false).into()))
        })
        .collect::<Result<_, String>>()?;
    let mut args = a.map.clone();
    args.insert("labels".into(), Value::List(labels));
    let ink = paint_or(a, "fill", "light5")?;
    axis(chart, Args::new(&args), scale, &values, dir, &ink, 1.)
}
