pub mod animation;
pub mod color;
pub mod io;
pub mod pixels;

pub use animation::Animation;
pub use panko::LayerBlendMode as BlendMode;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Node {
    Layer(usize),
    Group(u32),
}

pub struct Group {
    pub name: String,
    pub parent: Option<u32>,
    pub visible: bool,
    pub opacity: u8,
    pub blend_mode: BlendMode,
    pub clipped: bool,
}

pub struct Layer<R> {
    pub name: String,
    pub parent: Option<u32>,
    pub raster: R,
    pub visible: bool,
    pub opacity: u8,
    pub blend_mode: BlendMode,
    pub clipped: bool,
}

pub struct Document<R> {
    pub width: u32,
    pub height: u32,
    pub layers: Vec<Layer<R>>,
    pub groups: Vec<Group>,
    pub nodes: Vec<Node>,
    pub animation: Option<Animation>,
    /// Heap storage kept alive in addition to the original seekable source.
    pub retained_bytes: usize,
}

impl<R> Document<R> {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            layers: Vec::new(),
            groups: Vec::new(),
            nodes: Vec::new(),
            animation: None,
            retained_bytes: 0,
        }
    }

    pub fn push_layer(&mut self, layer: Layer<R>) {
        self.nodes.push(Node::Layer(self.layers.len()));
        self.layers.push(layer);
    }

    pub fn push_group(&mut self, group: Group) -> u32 {
        let id = self.groups.len() as u32;
        self.nodes.push(Node::Group(id));
        self.groups.push(group);
        id
    }
}

pub fn parse_blend_mode(name: &str, format: &str) -> Result<BlendMode, String> {
    use BlendMode::*;
    let key: String = name
        .chars()
        .filter(|c| !matches!(c, '_' | '-' | ' '))
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let key = key
        .strip_prefix("svg:")
        .or_else(|| key.strip_prefix("krita:"))
        .unwrap_or(&key);
    Ok(match key {
        "passthrough" | "pass" => PassThrough,
        "normal" | "srcover" | "norm" => Normal,
        "dissolve" | "diss" => Dissolve,
        "darken" | "darkenonly" | "dark" => Darken,
        "multiply" | "mul" => Multiply,
        "colorburn" | "burn" | "idiv" => ColorBurn,
        "linearburn" | "lbrn" => LinearBurn,
        "darkercolor" | "dkcl" => DarkerColor,
        "lighten" | "lightenonly" | "lite" => Lighten,
        "screen" | "scrn" => Screen,
        "colordodge" | "dodge" | "div" => ColorDodge,
        "lineardodge" | "add" | "addition" | "plus" | "lddg" => Add,
        "lightercolor" | "lgcl" => LighterColor,
        "overlay" | "over" => Overlay,
        "softlight" | "slit" => SoftLight,
        "hardlight" | "hlit" => HardLight,
        "vividlight" | "vlit" => VividLight,
        "linearlight" | "llit" => LinearLight,
        "pinlight" | "plit" => PinLight,
        "hardmix" | "hardmixphotoshop" | "hmix" => HardMix,
        "difference" | "diff" => Difference,
        "exclusion" | "smud" => Exclusion,
        "subtract" | "fsub" => Subtract,
        "divide" | "fdiv" => Divide,
        "reflect" => Reflect,
        "hue" => Hue,
        "saturation" | "sat" => Saturation,
        "color" | "colr" => Color,
        "luminosity" | "luminize" | "luminance" | "lum" => Luminosity,
        _ => return Err(format!("unsupported {format} blend mode {name:?}")),
    })
}
