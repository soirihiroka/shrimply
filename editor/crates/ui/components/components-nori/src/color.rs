use panko::Color;

pub mod picker;

pub const RECENT_LIMIT: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsva {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
    pub alpha: f32,
}

impl Hsva {
    pub fn from_color(color: Color<u8>) -> Self {
        let [hue, saturation, value, alpha] = color.to_hsva();
        Self {
            hue,
            saturation,
            value,
            alpha,
        }
    }

    pub fn color(self) -> Color<u8> {
        Color::from_hsva(self.hue, self.saturation, self.value, self.alpha)
    }

    pub fn update_color(self, color: Color<u8>) -> Self {
        let mut next = Self::from_color(color);
        if next.saturation <= f32::EPSILON || next.value <= f32::EPSILON {
            next.hue = self.hue;
        }
        next
    }
}

macro_rules! palette {
    ($($name:literal => $rgb:literal),* $(,)?) => {
        [$(($name, Color::from_rgb_u32($rgb))),*]
    };
}

pub const PALETTE: [(&str, Color<u8>); 45] = palette![
    "Very Light Blue" => 0x99c1f1, "Light Blue" => 0x62a0ea, "Blue" => 0x3584e4,
    "Dark Blue" => 0x1c71d8, "Very Dark Blue" => 0x1a5fb4,
    "Very Light Green" => 0x8ff0a4, "Light Green" => 0x57e389, "Green" => 0x33d17a,
    "Dark Green" => 0x2ec27e, "Very Dark Green" => 0x26a269,
    "Very Light Yellow" => 0xf9f06b, "Light Yellow" => 0xf8e45c, "Yellow" => 0xf6d32d,
    "Dark Yellow" => 0xf5c211, "Very Dark Yellow" => 0xe5a50a,
    "Very Light Orange" => 0xffbe6f, "Light Orange" => 0xffa348, "Orange" => 0xff7800,
    "Dark Orange" => 0xe66100, "Very Dark Orange" => 0xc64600,
    "Very Light Red" => 0xf66151, "Light Red" => 0xed333b, "Red" => 0xe01b24,
    "Dark Red" => 0xc01c28, "Very Dark Red" => 0xa51d2d,
    "Very Light Purple" => 0xdc8add, "Light Purple" => 0xc061cb, "Purple" => 0x9141ac,
    "Dark Purple" => 0x813d9c, "Very Dark Purple" => 0x613583,
    "Very Light Brown" => 0xcdab8f, "Light Brown" => 0xb5835a, "Brown" => 0x986a44,
    "Dark Brown" => 0x865e3c, "Very Dark Brown" => 0x63452c,
    "White" => 0xffffff, "Light Gray 1" => 0xf6f5f4, "Light Gray 2" => 0xdeddda,
    "Light Gray 3" => 0xc0bfbc, "Light Gray 4" => 0x9a9996,
    "Dark Gray 1" => 0x77767b, "Dark Gray 2" => 0x5e5c64, "Dark Gray 3" => 0x3d3846,
    "Dark Gray 4" => 0x241f31, "Black" => 0x000000,
];

/// Display the exact picker name, including opacity in the comparison.
/// Keep editable and serialized values in hex.
pub fn color_label(color: Color<u8>, with_alpha: bool) -> std::borrow::Cow<'static, str> {
    PALETTE
        .iter()
        .find(|(_, sample)| *sample == color)
        .map_or_else(
            || color_hex(color, with_alpha).into(),
            |&(name, _)| name.into(),
        )
}

pub fn color_hex(color: Color<u8>, with_alpha: bool) -> String {
    if with_alpha {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            color.r, color.g, color.b, color.a
        )
    } else {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    }
}

pub fn parse_hex(value: &str, with_alpha: bool) -> Option<Color<u8>> {
    let trimmed = value.trim();
    let digits = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if digits.len() > 16 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let mut buf = [0_u8; 17];
    buf[0] = b'#';
    buf[1..1 + digits.len()].copy_from_slice(digits.as_bytes());
    let mut color = panko::parse_css_color(std::str::from_utf8(&buf[..1 + digits.len()]).ok()?)?;
    if !with_alpha {
        color.a = u8::MAX;
    }
    Some(color)
}

pub fn remember_color(colors: &mut Vec<Color<u8>>, color: Color<u8>) {
    colors.retain(|recent| *recent != color);
    colors.insert(0, color);
    colors.truncate(RECENT_LIMIT);
}
