use super::DropdownState;

pub enum DropdownKey<'a> {
    Next,
    Previous,
    PageUp,
    PageDown,
    First,
    Last,
    Prefix(&'a str),
    Activate,
    OpenSubmenu,
}

impl DropdownState {
    /// Navigate logical indices, including rows outside the realized viewport.
    /// Disabled rows have no label. Return an index only for activation.
    pub fn navigate<'a>(
        &mut self,
        key: DropdownKey<'_>,
        count: usize,
        selected: Option<usize>,
        label: impl Fn(usize) -> Option<&'a str>,
    ) -> Option<usize> {
        use DropdownKey::*;
        let last = count.checked_sub(1)?;
        self.keyboard = true;
        let current = self.highlighted.filter(|&i| i < count);
        let enabled = |&i: &usize| label(i).is_some();
        let step = self.rows.saturating_sub(1).max(1);
        let start = current.map_or(0, |i| i + 1);
        let end = current.unwrap_or(count);
        let next = match key {
            Next => (start..count)
                .chain(0..if self.commands { start } else { 0 })
                .find(enabled),
            Previous => (0..end)
                .rev()
                .chain((if self.commands { end } else { count }..count).rev())
                .find(enabled),
            First => (0..count).find(enabled),
            Last => (0..count).rev().find(enabled),
            PageDown => {
                let at = (start + step - 1).min(last);
                (at..count).chain((start..at).rev()).find(enabled)
            }
            PageUp => {
                let at = end.saturating_sub(step);
                (0..=at).rev().chain(at + 1..end).find(enabled)
            }
            Prefix(text) => {
                let mut lower = None;
                (start..count).chain(0..start).find(|&i| {
                    label(i).is_some_and(|s| {
                        if text.is_ascii() && s.is_ascii() {
                            s.as_bytes()
                                .get(..text.len())
                                .is_some_and(|head| head.eq_ignore_ascii_case(text.as_bytes()))
                        } else {
                            let needle = lower.get_or_insert_with(|| text.to_lowercase());
                            s.to_lowercase().starts_with(needle.as_str())
                        }
                    })
                })
            }
            Activate => {
                return current
                    .filter(enabled)
                    .or_else(|| selected.filter(|&i| i < count).filter(enabled))
                    .or_else(|| (0..count).find(enabled));
            }
            OpenSubmenu => {
                return current
                    .filter(enabled)
                    .filter(|i| self.items.get(i).is_some_and(|item| item.submenu));
            }
        };
        if let Some(index) = next {
            self.highlight(index);
        }
        None
    }
}
