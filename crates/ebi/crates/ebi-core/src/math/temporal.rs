//! Ebi's temporal layout options translated to Ika.

use crate::{Fraction, Justify};

pub use ika::animation::temporal::{
    Interval, SmpteTimecode, Window, end, format_smpte_timecode, frame_index, nonnegative,
    smpte_timecode, viewport, writer_end,
};

pub fn alignment(
    justify: Justify,
    available: Fraction,
    occupied: Fraction,
    count: usize,
) -> Result<(Fraction, Fraction), String> {
    ika::animation::temporal::alignment(justify.into(), available, occupied, count)
}

impl From<Justify> for ika::animation::temporal::Justify {
    fn from(justify: Justify) -> Self {
        match justify {
            Justify::Start => Self::Start,
            Justify::Center => Self::Center,
            Justify::End => Self::End,
            Justify::SpaceBetween => Self::SpaceBetween,
            Justify::SpaceAround => Self::SpaceAround,
            Justify::SpaceEvenly => Self::SpaceEvenly,
        }
    }
}
