use core::arch::asm;
use core::num::NonZeroU8;
use core::ptr::{read_volatile, write_volatile};

use super::PlatformHal;

const UART_BASE: usize = 0x1000_0000;
const MTIME: usize = 0x0200_bff8;
const MTIMECMP: usize = 0x0200_4000;
const MSIP: usize = 0x0200_0000;
const PLIC: usize = 0x0c00_0000;
const ENABLE: usize = PLIC + 0x2000;
const THRESHOLD: usize = PLIC + 0x20_0000;
const CLAIM: usize = PLIC + 0x20_0004;
const SIFIVE_TEST: usize = 0x0010_0000;

pub struct QemuVirt;

#[cfg(target_arch = "riscv64")]
fn read_counter(address: usize) -> u64 {
    // SAFETY: Callers pass an aligned 64-bit CLINT counter register on QEMU virt.
    unsafe { read_volatile(address as *const u64) }
}

#[cfg(target_arch = "riscv32")]
fn read_counter(address: usize) -> u64 {
    let low = address as *const u32;
    let high = (address + 4) as *const u32;
    loop {
        // SAFETY: Both halves are aligned 32-bit registers of the requested CLINT counter.
        let upper = unsafe { read_volatile(high) };
        // SAFETY: The low half belongs to the same accessible CLINT counter.
        let lower = unsafe { read_volatile(low) };
        // SAFETY: Re-reading the high half detects rollover during the low read.
        if upper == unsafe { read_volatile(high) } {
            return (u64::from(upper) << 32) | u64::from(lower);
        }
    }
}

fn shutdown(value: u32) -> ! {
    // SAFETY: QEMU virt maps the aligned sifive_test control register at this address.
    unsafe { write_volatile(SIFIVE_TEST as *mut u32, value) };
    loop {
        // SAFETY: Shutdown is invoked in M-mode; WFI has no memory operands.
        unsafe { asm!("wfi") };
    }
}

impl PlatformHal for QemuVirt {
    #[cfg(not(test))]
    const SMP_SUPPORTED: bool = true;
    const UART_BASE: usize = UART_BASE;
    const UART_IRQ: u32 = 10;
    const UART_SIZE: usize = 8;
    const PLATFORM_ID: u64 = 1;
    const PMP_MODE: u64 = 1;

    fn early_init() {
        // SAFETY: QEMU virt exposes these byte-wide NS16550A registers in M-mode.
        unsafe {
            write_volatile((UART_BASE + 3) as *mut u8, 3);
            write_volatile((UART_BASE + 1) as *mut u8, 0);
        }
    }

    fn debug_putc(byte: u8) {
        // SAFETY: Both addresses are byte-wide NS16550A registers on QEMU virt.
        unsafe {
            while read_volatile((UART_BASE + 5) as *const u8) & 0x20 == 0 {}
            write_volatile(UART_BASE as *mut u8, byte);
        }
    }

    fn timer_now_ticks() -> u64 {
        read_counter(MTIME)
    }

    #[cfg(test)]
    fn timer_deadline_ticks(hart: usize) -> u64 {
        assert!(hart < crate::cpu::MAX_HARTS);
        read_counter(MTIMECMP + hart * 8)
    }

    fn timer_set_next_ticks(hart: usize, deadline: u64) {
        assert!(hart < crate::cpu::MAX_HARTS);
        let address = MTIMECMP + hart * 8;
        #[cfg(target_arch = "riscv64")]
        // SAFETY: MTIMECMP is an aligned, 64-bit QEMU virt CLINT register.
        unsafe {
            write_volatile(address as *mut u64, deadline);
        }
        #[cfg(target_arch = "riscv32")]
        // SAFETY: MTIMECMP halves are aligned 32-bit CLINT registers; the high-first
        // sequence avoids a transient earlier deadline.
        unsafe {
            let low = address as *mut u32;
            let high = (address + 4) as *mut u32;
            write_volatile(high, u32::MAX);
            write_volatile(low, deadline as u32);
            write_volatile(high, (deadline >> 32) as u32);
        }
    }

    fn timer_freq_hz() -> u64 {
        10_000_000
    }

    #[cfg(not(test))]
    fn start_secondary() -> bool {
        // SAFETY: MSIP for hart 1 is the aligned CLINT software-interrupt
        // register; hart 0 releases the secondary only after shared state is ready.
        unsafe {
            write_volatile((MSIP + 4) as *mut u32, 1);
            asm!("fence iorw, iorw");
        }
        true
    }

    fn send_ipi(hart: usize) {
        assert!(hart < crate::cpu::MAX_HARTS);
        // SAFETY: The checked hart selects its aligned CLINT MSIP register.
        unsafe { write_volatile((MSIP + hart * 4) as *mut u32, 1) };
    }

    fn clear_ipi(hart: usize) {
        assert!(hart < crate::cpu::MAX_HARTS);
        // SAFETY: The checked hart selects its aligned CLINT MSIP register.
        unsafe { write_volatile((MSIP + hart * 4) as *mut u32, 0) };
    }

    fn irq_init() {
        // SAFETY: These are aligned PLIC machine-context registers; mie is an
        // M-mode CSR and is accessed only by the IRQ-owning hart 0.
        unsafe {
            write_volatile(ENABLE as *mut u32, 0);
            write_volatile((ENABLE + 4) as *mut u32, 0);
            write_volatile(THRESHOLD as *mut u32, 0);
            asm!("csrs mie, {}", in(reg) 1usize << 11);
        }
    }

    fn irq_enable(irq: u32, enabled: bool) {
        assert!((1..64).contains(&irq));
        let register = (ENABLE + (irq as usize / 32) * 4) as *mut u32;
        let priority = (PLIC + irq as usize * 4) as *mut u32;
        // SAFETY: The checked IRQ selects aligned priority and enable registers
        // within the QEMU virt PLIC machine context; the kernel owns this context.
        unsafe {
            let bits = read_volatile(register);
            let mask = 1u32 << (irq % 32);
            write_volatile(priority, u32::from(enabled));
            write_volatile(register, if enabled { bits | mask } else { bits & !mask });
        }
    }

    fn irq_claim() -> Option<u32> {
        // SAFETY: CLAIM is the aligned PLIC claim register for hart 0 M-mode.
        match unsafe { read_volatile(CLAIM as *const u32) } {
            0 => None,
            irq => Some(irq),
        }
    }

    fn irq_complete(irq: u32) {
        // SAFETY: CLAIM is the aligned PLIC completion register for hart 0 M-mode;
        // scheduler ownership checks pair completion with an in-flight claim.
        unsafe { write_volatile(CLAIM as *mut u32, irq) };
    }

    fn watchdog_init(_timeout_ms: u32) {}

    fn watchdog_kick() {}

    fn watchdog_reboot() -> ! {
        loop {
            // SAFETY: Panic shutdown executes in M-mode; WFI has no memory operands.
            unsafe { asm!("wfi") };
        }
    }

    fn boot_select() -> Result<(), super::BootSelectError> {
        Err(super::BootSelectError::Unsupported)
    }

    fn shutdown_ok() -> ! {
        shutdown(0x5555)
    }

    fn shutdown_fail(code: NonZeroU8) -> ! {
        shutdown(((code.get() as u32) << 16) | 0x3333)
    }
}
