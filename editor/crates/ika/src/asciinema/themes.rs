//! Built-in terminal color schemes and asciicast header theme parsing.
use panko::Color;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThemePalette {
    pub fg: [u8; 3],
    pub bg: [u8; 3],
    pub palette: [[u8; 3]; 16],
}

impl ThemePalette {
    pub fn fg_color(&self) -> Color {
        rgb(self.fg)
    }

    pub fn bg_color(&self) -> Color {
        rgb(self.bg)
    }

    /// Resolve a standard 256-color terminal index (0..16 palette, 16..232 cube, 232..256 gray).
    pub fn indexed(&self, index: u8) -> [u8; 3] {
        match index {
            0..=15 => self.palette[usize::from(index)],
            16..=231 => {
                let i = index - 16;
                let r = i / 36;
                let g = (i % 36) / 6;
                let b = i % 6;
                let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                [level(r), level(g), level(b)]
            }
            232..=255 => {
                let v = 8 + (index - 232) * 10;
                [v, v, v]
            }
        }
    }

    /// Parse a theme from asciicast v2/v3 header fields (`fg`, `bg`, colon-separated `palette`).
    pub fn from_header(fg: Option<&str>, bg: Option<&str>, palette: Option<&str>) -> Option<Self> {
        let base = ThemePreset::Asciinema.palette();
        let parsed_fg = fg.and_then(parse_color);
        let parsed_bg = bg.and_then(parse_color);
        let parsed_palette = palette.and_then(parse_palette);
        if parsed_fg.is_none() && parsed_bg.is_none() && parsed_palette.is_none() {
            return None;
        }
        Some(Self {
            fg: parsed_fg.unwrap_or(base.fg),
            bg: parsed_bg.unwrap_or(base.bg),
            palette: parsed_palette.unwrap_or(base.palette),
        })
    }
}

pub(crate) fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgba(
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    )
}

fn parse_color(raw: &str) -> Option<[u8; 3]> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if !hex.is_ascii() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        return match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()?;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()?;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()?;
                Some([r * 17, g * 17, b * 17])
            }
            6 => Some([
                u8::from_str_radix(&hex[0..2], 16).ok()?,
                u8::from_str_radix(&hex[2..4], 16).ok()?,
                u8::from_str_radix(&hex[4..6], 16).ok()?,
            ]),
            _ => None,
        };
    }
    if let Some(rest) = s.strip_prefix("rgb:") {
        let mut parts = rest.split('/');
        let parse_chan = |part: &str| -> Option<u8> {
            match part.len() {
                1 => u8::from_str_radix(part, 16).ok().map(|v| v * 17),
                2 => u8::from_str_radix(part, 16).ok(),
                4 => u16::from_str_radix(part, 16).ok().map(|v| (v >> 8) as u8),
                _ => None,
            }
        };
        let r = parse_chan(parts.next()?)?;
        let g = parse_chan(parts.next()?)?;
        let b = parse_chan(parts.next()?)?;
        return Some([r, g, b]);
    }
    None
}

fn parse_palette(raw: &str) -> Option<[[u8; 3]; 16]> {
    let colors: Vec<[u8; 3]> = raw.split(':').filter_map(parse_color).collect();
    if colors.len() >= 16 {
        let mut out = [[0u8; 3]; 16];
        out.copy_from_slice(&colors[..16]);
        Some(out)
    } else if colors.len() >= 8 {
        let mut out = [[0u8; 3]; 16];
        out[..8].copy_from_slice(&colors[..8]);
        out[8..16].copy_from_slice(&colors[..8]);
        Some(out)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreset {
    #[default]
    Auto,
    Asciinema,
    Dracula,
    Monokai,
    Nord,
    SolarizedDark,
    SolarizedLight,
    GruvboxDark,
    GruvboxLight,
    CatppuccinMocha,
    CatppuccinLatte,
    OneDark,
    TokyoNight,
    Tango,
    #[serde(rename = "github_dark")]
    GitHubDark,
    #[serde(rename = "github_light")]
    GitHubLight,
}

impl ThemePreset {
    pub const ALL: &'static [Self] = &[
        Self::Auto,
        Self::Asciinema,
        Self::Dracula,
        Self::Monokai,
        Self::Nord,
        Self::SolarizedDark,
        Self::SolarizedLight,
        Self::GruvboxDark,
        Self::GruvboxLight,
        Self::CatppuccinMocha,
        Self::CatppuccinLatte,
        Self::OneDark,
        Self::TokyoNight,
        Self::Tango,
        Self::GitHubDark,
        Self::GitHubLight,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Asciinema => "asciinema",
            Self::Dracula => "dracula",
            Self::Monokai => "monokai",
            Self::Nord => "nord",
            Self::SolarizedDark => "solarized_dark",
            Self::SolarizedLight => "solarized_light",
            Self::GruvboxDark => "gruvbox_dark",
            Self::GruvboxLight => "gruvbox_light",
            Self::CatppuccinMocha => "catppuccin_mocha",
            Self::CatppuccinLatte => "catppuccin_latte",
            Self::OneDark => "one_dark",
            Self::TokyoNight => "tokyo_night",
            Self::Tango => "tango",
            Self::GitHubDark => "github_dark",
            Self::GitHubLight => "github_light",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let normalized = name.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        Self::ALL
            .iter()
            .copied()
            .find(|preset| preset.as_str() == normalized)
    }

    pub fn resolve(self, embedded: Option<&ThemePalette>) -> ThemePalette {
        match self {
            Self::Auto => embedded
                .copied()
                .unwrap_or_else(|| Self::Asciinema.palette()),
            other => other.palette(),
        }
    }

    pub const fn palette(self) -> ThemePalette {
        const fn hex(v: u32) -> [u8; 3] {
            [
                ((v >> 16) & 0xff) as u8,
                ((v >> 8) & 0xff) as u8,
                (v & 0xff) as u8,
            ]
        }
        match self {
            Self::Auto | Self::Asciinema => ThemePalette {
                fg: hex(0xcccccc),
                bg: hex(0x121314),
                palette: [
                    hex(0x000000),
                    hex(0xdd3c69),
                    hex(0x4ebf22),
                    hex(0xddaf3c),
                    hex(0x26b0d7),
                    hex(0xb954e1),
                    hex(0x54e1b9),
                    hex(0xd9d9d9),
                    hex(0x4d4d4d),
                    hex(0xdd3c69),
                    hex(0x4ebf22),
                    hex(0xddaf3c),
                    hex(0x26b0d7),
                    hex(0xb954e1),
                    hex(0x54e1b9),
                    hex(0xffffff),
                ],
            },
            Self::Dracula => ThemePalette {
                fg: hex(0xf8f8f2),
                bg: hex(0x282a36),
                palette: [
                    hex(0x21222c),
                    hex(0xff5555),
                    hex(0x50fa7b),
                    hex(0xf1fa8c),
                    hex(0xbd93f9),
                    hex(0xff79c6),
                    hex(0x8be9fd),
                    hex(0xf8f8f2),
                    hex(0x6272a4),
                    hex(0xff6e6e),
                    hex(0x69ff94),
                    hex(0xffffa5),
                    hex(0xd6acff),
                    hex(0xff92df),
                    hex(0xa4ffff),
                    hex(0xffffff),
                ],
            },
            Self::Monokai => ThemePalette {
                fg: hex(0xf8f8f2),
                bg: hex(0x272822),
                palette: [
                    hex(0x272822),
                    hex(0xf92672),
                    hex(0xa6e22e),
                    hex(0xf4bf75),
                    hex(0x66d9ef),
                    hex(0xae81ff),
                    hex(0xa1efe4),
                    hex(0xf8f8f2),
                    hex(0x75715e),
                    hex(0xf92672),
                    hex(0xa6e22e),
                    hex(0xf4bf75),
                    hex(0x66d9ef),
                    hex(0xae81ff),
                    hex(0xa1efe4),
                    hex(0xf9f8f5),
                ],
            },
            Self::Nord => ThemePalette {
                fg: hex(0xd8dee9),
                bg: hex(0x2e3440),
                palette: [
                    hex(0x3b4252),
                    hex(0xbf616a),
                    hex(0xa3be8c),
                    hex(0xebcb8b),
                    hex(0x81a1c1),
                    hex(0xb48ead),
                    hex(0x88c0d0),
                    hex(0xe5e9f0),
                    hex(0x4c566a),
                    hex(0xbf616a),
                    hex(0xa3be8c),
                    hex(0xebcb8b),
                    hex(0x81a1c1),
                    hex(0xb48ead),
                    hex(0x8fbcbb),
                    hex(0xeceff4),
                ],
            },
            Self::SolarizedDark => ThemePalette {
                fg: hex(0x839496),
                bg: hex(0x002b36),
                palette: [
                    hex(0x073642),
                    hex(0xdc322f),
                    hex(0x859900),
                    hex(0xb58900),
                    hex(0x268bd2),
                    hex(0xd33682),
                    hex(0x2aa198),
                    hex(0xeee8d5),
                    hex(0x002b36),
                    hex(0xcb4b16),
                    hex(0x586e75),
                    hex(0x657b83),
                    hex(0x839496),
                    hex(0x6c71c4),
                    hex(0x93a1a1),
                    hex(0xfdf6e3),
                ],
            },
            Self::SolarizedLight => ThemePalette {
                fg: hex(0x657b83),
                bg: hex(0xfdf6e3),
                palette: [
                    hex(0x073642),
                    hex(0xdc322f),
                    hex(0x859900),
                    hex(0xb58900),
                    hex(0x268bd2),
                    hex(0xd33682),
                    hex(0x2aa198),
                    hex(0xeee8d5),
                    hex(0x002b36),
                    hex(0xcb4b16),
                    hex(0x586e75),
                    hex(0x657b83),
                    hex(0x839496),
                    hex(0x6c71c4),
                    hex(0x93a1a1),
                    hex(0xfdf6e3),
                ],
            },
            Self::GruvboxDark => ThemePalette {
                fg: hex(0xebdbb2),
                bg: hex(0x282828),
                palette: [
                    hex(0x282828),
                    hex(0xcc241d),
                    hex(0x98971a),
                    hex(0xd79921),
                    hex(0x458588),
                    hex(0xb16286),
                    hex(0x689d6a),
                    hex(0xa89984),
                    hex(0x928374),
                    hex(0xfb4934),
                    hex(0xb8bb26),
                    hex(0xfabd2f),
                    hex(0x83a598),
                    hex(0xd3869b),
                    hex(0x8ec07c),
                    hex(0xebdbb2),
                ],
            },
            Self::GruvboxLight => ThemePalette {
                fg: hex(0x3c3836),
                bg: hex(0xfbf1c7),
                palette: [
                    hex(0xfbf1c7),
                    hex(0xcc241d),
                    hex(0x98971a),
                    hex(0xd79921),
                    hex(0x458588),
                    hex(0xb16286),
                    hex(0x689d6a),
                    hex(0x7c6f64),
                    hex(0x928374),
                    hex(0x9d0006),
                    hex(0x79740e),
                    hex(0xb57614),
                    hex(0x076678),
                    hex(0x8f3f71),
                    hex(0x427b58),
                    hex(0x3c3836),
                ],
            },
            Self::CatppuccinMocha => ThemePalette {
                fg: hex(0xcdd6f4),
                bg: hex(0x1e1e2e),
                palette: [
                    hex(0x45475a),
                    hex(0xf38ba8),
                    hex(0xa6e3a1),
                    hex(0xf9e2af),
                    hex(0x89b4fa),
                    hex(0xf5c2e7),
                    hex(0x94e2d5),
                    hex(0xbac2de),
                    hex(0x585b70),
                    hex(0xf38ba8),
                    hex(0xa6e3a1),
                    hex(0xf9e2af),
                    hex(0x89b4fa),
                    hex(0xf5c2e7),
                    hex(0x94e2d5),
                    hex(0xa6adc8),
                ],
            },
            Self::CatppuccinLatte => ThemePalette {
                fg: hex(0x4c4f69),
                bg: hex(0xeff1f5),
                palette: [
                    hex(0x5c5f77),
                    hex(0xd20f39),
                    hex(0x40a02b),
                    hex(0xdf8e1d),
                    hex(0x1e66f5),
                    hex(0xea76cb),
                    hex(0x179299),
                    hex(0xacb0be),
                    hex(0x6c6f85),
                    hex(0xd20f39),
                    hex(0x40a02b),
                    hex(0xdf8e1d),
                    hex(0x1e66f5),
                    hex(0xea76cb),
                    hex(0x179299),
                    hex(0xbcc0cc),
                ],
            },
            Self::OneDark => ThemePalette {
                fg: hex(0xabb2bf),
                bg: hex(0x282c34),
                palette: [
                    hex(0x282c34),
                    hex(0xe06c75),
                    hex(0x98c379),
                    hex(0xe5c07b),
                    hex(0x61afef),
                    hex(0xc678dd),
                    hex(0x56b6c2),
                    hex(0xabb2bf),
                    hex(0x5c6370),
                    hex(0xe06c75),
                    hex(0x98c379),
                    hex(0xe5c07b),
                    hex(0x61afef),
                    hex(0xc678dd),
                    hex(0x56b6c2),
                    hex(0xffffff),
                ],
            },
            Self::TokyoNight => ThemePalette {
                fg: hex(0xc0caf5),
                bg: hex(0x1a1b26),
                palette: [
                    hex(0x15161e),
                    hex(0xf7768e),
                    hex(0x9ece6a),
                    hex(0xe0af68),
                    hex(0x7aa2f7),
                    hex(0xbb9af7),
                    hex(0x7dcfff),
                    hex(0xa9b1d6),
                    hex(0x414868),
                    hex(0xf7768e),
                    hex(0x9ece6a),
                    hex(0xe0af68),
                    hex(0x7aa2f7),
                    hex(0xbb9af7),
                    hex(0x7dcfff),
                    hex(0xc0caf5),
                ],
            },
            Self::Tango => ThemePalette {
                fg: hex(0xcccccc),
                bg: hex(0x121314),
                palette: [
                    hex(0x000000),
                    hex(0xcc0000),
                    hex(0x4e9a06),
                    hex(0xc4a000),
                    hex(0x3465a4),
                    hex(0x75507b),
                    hex(0x06989a),
                    hex(0xd3d7cf),
                    hex(0x555753),
                    hex(0xef2929),
                    hex(0x8ae234),
                    hex(0xfce94f),
                    hex(0x729fcf),
                    hex(0xad7fa8),
                    hex(0x34e2e2),
                    hex(0xeeeeec),
                ],
            },
            Self::GitHubDark => ThemePalette {
                fg: hex(0xe6edf3),
                bg: hex(0x0d1117),
                palette: [
                    hex(0x484f58),
                    hex(0xff7b72),
                    hex(0x3fb950),
                    hex(0xd29922),
                    hex(0x58a6ff),
                    hex(0xbc8cff),
                    hex(0x39c5cf),
                    hex(0xb1bac4),
                    hex(0x6e7681),
                    hex(0xffa198),
                    hex(0x56d364),
                    hex(0xe3b341),
                    hex(0x79c0ff),
                    hex(0xd2a8ff),
                    hex(0x56d4dd),
                    hex(0xf0f6fc),
                ],
            },
            Self::GitHubLight => ThemePalette {
                fg: hex(0x1f2328),
                bg: hex(0xffffff),
                palette: [
                    hex(0x24292f),
                    hex(0xcf222e),
                    hex(0x116329),
                    hex(0x4d2d00),
                    hex(0x0969da),
                    hex(0x8250df),
                    hex(0x1b7c83),
                    hex(0x6e7781),
                    hex(0x57606a),
                    hex(0xa40e26),
                    hex(0x1a7f37),
                    hex(0x633c01),
                    hex(0x218bff),
                    hex(0xa475f9),
                    hex(0x3192aa),
                    hex(0x8c959f),
                ],
            },
        }
    }
}
