shrimply_property_model::define_modifier! {
    #[serde(default)]
    pub struct CacheModifier("Cache", ["bake", "render cache", "proxy"]) {
        plain quality: CacheQuality = CacheQuality::Balanced,
    }
}

#[shrimply_property_model::model_enum(display)]
pub enum CacheQuality {
    Compact,
    #[default]
    Balanced,
    High,
    Lossless,
}

impl CacheQuality {
    pub const fn qp(self) -> u32 {
        match self {
            Self::Compact => 32,
            Self::Balanced => 20,
            Self::High => 12,
            Self::Lossless => 0,
        }
    }
}
