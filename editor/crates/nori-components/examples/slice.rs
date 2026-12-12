//! Render one retained component without starting the editor or a compositor.
//! Add a case to draw() or use a separate example with SLICE=example_name.
use ika::gpu::canvas::Canvas;
use nori_components::{
    Button, ButtonStyle, CheckButton, ComboRow, ControlEvent, Frame, ResolvedTheme, RowGroup,
    SpinRow, Style, Switch, TextField, Theme, Tree,
    canvas::{Rect, with_typography},
    scroll_effect::{Edge, draw_overshoot},
    text_entry::TextEntry,
};
use nori_signals::Runtime;

#[derive(Clone, Copy)]
enum Sample {
    Button,
    Radio,
    Switch,
    Combo,
    Spin,
    Search,
    Overshoot,
    Slider(f32),
}

impl Sample {
    fn draw(
        self,
        ui: &mut Frame<'_, u8, ResolvedTheme>,
        rect: Rect,
        entry: &mut TextEntry,
        selected: bool,
    ) {
        match self {
            Self::Slider(fraction) => ui.draw(
                nori_components::scale::Scale {
                    label: "Playback",
                    action: 0,
                    axis: if rect.width() >= rect.height() {
                        nori::split::Axis::Horizontal
                    } else {
                        nori::split::Axis::Vertical
                    },
                    fraction,
                },
                rect,
            ),
            Self::Button => ui.draw(
                Button::new("Check Connection", 0)
                    .selected(selected)
                    .style(ButtonStyle::TEXT),
                rect,
            ),
            Self::Radio => ui.draw(
                CheckButton::new("Server", 0).radio(true).checked(selected),
                rect,
            ),
            Self::Search => TextField::new(entry)
                .placeholder("Search settings")
                .show_search(ui, rect, 0, 1, "Search settings"),
            Self::Overshoot => draw_overshoot(
                ui.painter.canvas(),
                rect,
                Edge::Top,
                100.,
                ui.colors().foreground,
            ),
            Self::Switch | Self::Combo | Self::Spin => RowGroup::new(&ui.theme).show(
                ui,
                rect,
                &[self],
                |_| rect.height(),
                |ui, _, slot| match self {
                    Self::Switch => Switch::new("Preview zoom and pan", 0)
                        .checked(selected)
                        .show_row(ui, slot, ""),
                    Self::Combo => ui.draw(ComboRow::new("Color Scheme", "System", 0), slot),
                    Self::Spin => ui.draw(
                        SpinRow {
                            title: "Font Size",
                            subtitle: "",
                            value: "32",
                            draft: None,
                            edit: 0,
                            steps: [(1, "Decrease", true), (2, "Increase", true)],
                            disabled: false,
                        },
                        slot,
                    ),
                    _ => unreachable!(),
                },
            ),
        }
    }
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let name = args.next().unwrap_or_else(|| "switch".into());
    let (mut sample, width, height) = match name.as_str() {
        "button" => (Sample::Button, 180, 34),
        "search" => (Sample::Search, 232, 34),
        "radio" => (Sample::Radio, 52, 52),
        "switch" => (Sample::Switch, 354, 52),
        "combo" => (Sample::Combo, 354, 52),
        "spin" => (Sample::Spin, 354, 52),
        "slider" => (Sample::Slider(0.4), 320, 48),
        "overshoot" => (Sample::Overshoot, 400, 100),
        _ => {
            return Err(
                "Choose button, search, radio, switch, combo, spin, slider or overshoot".into(),
            );
        }
    };
    let style =
        Style::from_id(&args.next().unwrap_or_else(|| "adwaita".into())).ok_or("Unknown theme")?;
    let dark = match args.next().as_deref() {
        Some("dark") => true,
        None | Some("light") => false,
        _ => return Err("Expected light or dark".into()),
    };
    let state = args.next().unwrap_or_else(|| "idle".into());
    let (width, height) = if let Some(size) = args.next() {
        let (w, h) = size.split_once('x').ok_or("Expected WIDTHxHEIGHT")?;
        let dimension = |s: &str| {
            s.parse::<u32>()
                .ok()
                .filter(|x| (1..=4096).contains(x))
                .ok_or("Invalid dimension")
        };
        (dimension(w)?, dimension(h)?)
    } else {
        (width, height)
    };
    let path = args
        .next()
        .unwrap_or_else(|| format!("target/nori-{name}.png"));
    if let Sample::Slider(value) = &mut sample {
        if let Some(input) = args.next() {
            *value = input
                .parse::<f32>()
                .ok()
                .filter(|v| (0.0..=1.0).contains(v))
                .ok_or("Expected slider value in [0, 1]")?;
        }
    }
    let theme = ResolvedTheme::new(style, dark);
    let runtime = Runtime::new(|| {});
    let mut tree = Tree::new(
        &runtime,
        || {},
        |mount| {
            mount.component(move |_| {
                let mut entry = TextEntry::new(String::new());
                move |ui, rect, selected: &bool| sample.draw(ui, rect, &mut entry, *selected)
            })
        },
    );
    let bounds = Rect::from_xywh(12., 12., width as f32, height as f32);
    let size = [width + 24, height + 24];
    let render = |tree: &mut Tree<u8, ResolvedTheme, bool>| {
        let canvas = Canvas::new(size);
        let active = with_typography(theme.typography(), || {
            tree.render(&canvas, bounds, theme, &(state == "selected"))
        });
        (canvas, active)
    };
    render(&mut tree);
    match state.as_str() {
        "hover" => tree.motion(Some(bounds.center())),
        "pressed" => {
            tree.dispatch(ControlEvent::Press(bounds.center()));
        }
        "focus" => {
            tree.dispatch(ControlEvent::FocusNext { reverse: false });
        }
        "idle" | "selected" => {}
        _ => return Err("Expected idle, selected, focus, hover or pressed".into()),
    }
    let start = std::time::Instant::now();
    let canvas = loop {
        let (canvas, active) = render(&mut tree);
        if !active || start.elapsed() >= std::time::Duration::from_secs(1) {
            break canvas;
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
    };
    let pixels = canvas.read_straight_rgba(theme.palette().background)?;
    let png = ika::image::encode_png(size[0], size[1], &pixels)?;
    std::fs::write(&path, png).map_err(|error| error.to_string())?;
    println!("{path}");
    Ok(())
}
