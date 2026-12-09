use rustix::termios::{OptionalActions, Termios, tcgetattr, tcgetwinsize, tcsetattr};
use std::io::{self, stdin, stdout};

pub(super) struct Mode(Termios);

impl Mode {
    pub(super) fn enter() -> io::Result<Self> {
        let previous = tcgetattr(stdin())?;
        let mut raw = previous.clone();
        raw.make_raw();
        raw.output_modes = previous.output_modes;
        tcsetattr(stdin(), OptionalActions::Now, &raw)?;
        Ok(Self(previous))
    }

    pub(super) fn columns(&self) -> usize {
        tcgetwinsize(stdout())
            .ok()
            .map(|size| usize::from(size.ws_col))
            .filter(|width| *width != 0)
            .unwrap_or(80)
    }
}

impl Drop for Mode {
    fn drop(&mut self) {
        let _ = tcsetattr(stdin(), OptionalActions::Now, &self.0);
    }
}
