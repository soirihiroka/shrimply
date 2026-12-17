use super::{Time, TrackItems};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

snake_enum! {
    pub enum CommentColor {
        Red,
        Orange,
        #[default]
        Yellow,
        Green,
        Blue,
        Purple,
    }
}

impl CommentColor {
    pub const ALL: [Self; 6] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Purple,
    ];
    pub const fn label(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommentItem {
    pub id: Uuid,
    pub start: Time,
    pub end: Time,
    pub text: String,
    #[serde(default)]
    pub color: CommentColor,
    #[serde(default)]
    pub group_id: Option<u64>,
}

impl CommentItem {
    pub fn new(start: Time, end: Time, text: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            start,
            end,
            text,
            color: CommentColor::default(),
            group_id: None,
        }
    }
}

default_struct! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct CommentTrack {
        pub id: Uuid = Uuid::new_v4(),
        pub enabled: bool = true,
        pub items: TrackItems<CommentItem>,
    }
}

/// Marker anchored in a clip's source-media time so it follows moves, trims, splits, and speed changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipMarker {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub at: Time,
    #[serde(default)]
    pub duration: Time,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub color: CommentColor,
}

impl ClipMarker {
    pub fn new(at: Time, text: String) -> Self {
        Self {
            id: Uuid::new_v4(),
            at,
            duration: Time::ZERO,
            text,
            color: CommentColor::default(),
        }
    }
}
