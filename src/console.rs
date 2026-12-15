//! Early boot, panic, and test diagnostics only.

use crate::platform::{Platform, PlatformHal};
use core::fmt::{self, Write};

struct Uart;

pub fn write_byte(byte: u8) {
    Platform::debug_putc(byte);
}

impl Write for Uart {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            write_byte(byte);
        }
        Ok(())
    }
}

pub fn write(args: fmt::Arguments<'_>) {
    Uart.write_fmt(args).expect("UART write failed");
}

macro_rules! print {
    ($($arg:tt)*) => {
        $crate::console::write(format_args!($($arg)*))
    };
}

macro_rules! println {
    () => {
        $crate::print!("\n")
    };
    ($($arg:tt)*) => {
        $crate::console::write(format_args!("{}\n", format_args!($($arg)*)))
    };
}

pub(crate) use print;
pub(crate) use println;
