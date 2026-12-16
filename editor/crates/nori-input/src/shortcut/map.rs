//! Build bindings when preferences change. Key events only search the active scopes.
use super::Chord;

/// Entries keep declaration order for aliases and menu labels. The caller supplies
/// the focus chain, most specific first. Unbound commands have no entries.
#[derive(Clone, PartialEq, Eq)]
pub struct Keymap<C, S>(Box<[(C, S, Chord)]>);

impl<C, S> FromIterator<(C, S, Chord)> for Keymap<C, S> {
    fn from_iter<I: IntoIterator<Item = (C, S, Chord)>>(entries: I) -> Self {
        Self(entries.into_iter().collect())
    }
}

impl<C: Copy + Eq, S: Copy + Eq> Keymap<C, S> {
    pub fn bindings(&self, command: C) -> impl Iterator<Item = Chord> + '_ {
        self.0
            .iter()
            .filter_map(move |&(cmd, _, chord)| (cmd == command).then_some(chord))
    }

    pub fn resolve(&self, scopes: &[S], chord: Chord) -> Option<C> {
        scopes.iter().find_map(|&scope| {
            self.0
                .iter()
                .find_map(|&(cmd, s, key)| (s == scope && key == chord).then_some(cmd))
        })
    }

    pub fn conflict(&self, command: C, chord: Chord, overlaps: impl Fn(S) -> bool) -> Option<C> {
        self.0.iter().find_map(|&(cmd, scope, key)| {
            (cmd != command && chord == key && overlaps(scope)).then_some(cmd)
        })
    }
}
