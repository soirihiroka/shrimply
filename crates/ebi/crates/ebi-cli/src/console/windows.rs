use std::io;
use windows_sys::Win32::{
    Foundation::HANDLE,
    System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT,
        ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING,
        GetConsoleMode, GetConsoleScreenBufferInfo, GetStdHandle, STD_INPUT_HANDLE,
        STD_OUTPUT_HANDLE, SetConsoleMode,
    },
};

pub(super) struct Mode {
    input: HANDLE,
    original_input: u32,
    output: HANDLE,
    original_output: u32,
}

impl Mode {
    pub(super) fn enter() -> io::Result<Self> {
        let (mut original_input, mut original_output) = (0, 0);
        // These handles are owned by the process. The guard only changes console modes.
        unsafe {
            let input = GetStdHandle(STD_INPUT_HANDLE);
            let output = GetStdHandle(STD_OUTPUT_HANDLE);
            if GetConsoleMode(input, &mut original_input) == 0
                || GetConsoleMode(output, &mut original_output) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let mode = Self {
                input,
                original_input,
                output,
                original_output,
            };
            let raw = (original_input
                & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT))
                | ENABLE_VIRTUAL_TERMINAL_INPUT;
            if SetConsoleMode(input, raw) == 0
                || SetConsoleMode(
                    output,
                    original_output | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING,
                ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(mode)
        }
    }

    pub(super) fn columns(&self) -> usize {
        let mut size = CONSOLE_SCREEN_BUFFER_INFO::default();
        if unsafe { GetConsoleScreenBufferInfo(self.output, &mut size) } != 0 {
            (size.srWindow.Right - size.srWindow.Left + 1) as usize
        } else {
            80
        }
    }
}

impl Drop for Mode {
    fn drop(&mut self) {
        unsafe {
            SetConsoleMode(self.input, self.original_input);
            SetConsoleMode(self.output, self.original_output);
        }
    }
}
