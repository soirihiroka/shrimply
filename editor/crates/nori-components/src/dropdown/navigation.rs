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
        let next = match key {
            Next => {
                let start = current.map_or(0, |i| i + 1);
                let wrap = if self.commands { start } else { 0 };
                (start..count).chain(0..wrap).find(enabled)
            }
            Previous => {
                let end = current.unwrap_or(count);
                let wrap = if self.commands { end } else { count };
                (0..end).rev().chain((wrap..count).rev()).find(enabled)
            }
            First => (0..count).find(enabled),
            Last => (0..count).rev().find(enabled),
            PageDown => {
                let start = current.map_or(0, |i| i + 1);
                let at = (start + step - 1).min(last);
                (at..count).chain((start..at).rev()).find(enabled)
            }
            PageUp => {
                let end = current.unwrap_or(count);
                let at = end.saturating_sub(step);
                (0..=at).rev().chain(at + 1..end).find(enabled)
            }
            Prefix(text) => {
                let prefix = text.to_lowercase();
                let start = current.map_or(0, |i| i + 1);
                (start..count)
                    .chain(0..start)
                    .find(|&i| label(i).is_some_and(|s| s.to_lowercase().starts_with(&prefix)))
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
