use core::arch::asm;
use core::panic::PanicInfo;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::platform::{Platform, PlatformHal};

static PANIC_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

fn write_bytes(bytes: &[u8]) {
    for &byte in bytes {
        Platform::debug_putc(byte);
    }
}

fn write_decimal(mut value: usize) {
    let mut digits = [0u8; 20];
    let mut length = 0;
    loop {
        digits[length] = b'0' + (value % 10) as u8;
        length += 1;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    while length != 0 {
        length -= 1;
        Platform::debug_putc(digits[length]);
    }
}

fn write_hex(value: usize) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    write_bytes(b"0x");
    for shift in (0..usize::BITS).step_by(4).rev() {
        Platform::debug_putc(HEX[(value >> shift) & 0xf]);
    }
}

#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    // SAFETY: Panic runs in M-mode; prevent interrupts from interrupting diagnostics.
    unsafe { asm!("csrci mstatus, 8") };
    #[cfg(feature = "platform-rp2350")]
    {
        Platform::watchdog_stop();
    }
    if PANIC_IN_PROGRESS.swap(true, Ordering::AcqRel) {
        loop {
            // SAFETY: The first panic owner will complete the diagnostic and
            // halt; this M-mode hart waits without touching shared state.
            unsafe { asm!("wfi") };
        }
    }
    let (hart, cause, epc, value): (usize, usize, usize, usize);
    // SAFETY: The panic handler runs in M-mode on a supported RISC-V hart;
    // these CSRs describe the current hart's trap state and read no memory.
    unsafe {
        asm!("csrr {}, mhartid", out(reg) hart);
        asm!("csrr {}, mcause", out(reg) cause);
        asm!("csrr {}, mepc", out(reg) epc);
        asm!("csrr {}, mtval", out(reg) value);
    }
    write_bytes(b"[PANIC] hart=");
    write_decimal(hart);
    write_bytes(b" mcause=");
    write_hex(cause);
    write_bytes(b" mepc=");
    write_hex(epc);
    write_bytes(b" mtval=");
    write_hex(value);
    write_bytes(b"\r\n");
    crate::console::write(format_args!("{}\r\n", info));
    loop {
        // SAFETY: Diagnostics are complete and interrupts are disabled in M-mode.
        unsafe { asm!("wfi") };
    }
}
