use core::arch::asm;
use core::num::NonZeroU8;
use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{AtomicU32, Ordering};

use super::PlatformHal;

const UART: usize = 0x4007_0000;
const WATCHDOG: usize = 0x400d_8000;
const TICKS: usize = 0x4010_8000;
const PSM: usize = 0x4001_8000;
const SIO: usize = 0xd000_0000;
const FIFO_ST: usize = SIO + 0x50;
const FIFO_WR: usize = SIO + 0x54;
const FIFO_RD: usize = SIO + 0x58;
const RISCV_SOFTIRQ: usize = SIO + 0x1a0;
const GPIO25_CTRL: usize = 0x4002_80cc;
const GPIO25_PAD: usize = 0x4003_8068;
const GPIO4_CTRL: usize = 0x4002_8024;
const GPIO5_CTRL: usize = 0x4002_802c;
const GPIO4_PAD: usize = 0x4003_8014;
const GPIO5_PAD: usize = 0x4003_8018;
const I2C_PAD_CONFIG: u32 = (1 << 6) | (1 << 3);
const GPIO25_MASK: u32 = 1 << 25;
const GPIO_NSMASK0: usize = 0x4006_000c;
const MTIME_CTRL: usize = SIO + 0x1a4;
const MTIME_ENABLE_FULLSPEED: u32 = (1 << 0) | (1 << 1);
const MTIME: usize = SIO + 0x1b0;
const MTIMECMP: usize = SIO + 0x1b8;
const UART_IRQ: u32 = 33;
const ROM_TABLE_LOOKUP_ENTRY: usize = 0x7dfa;
const ROM_FUNC_REBOOT: u32 = 0x4252;
const ROM_FUNC_RISCV: u32 = 1;
const REBOOT_BOOTSEL_NO_RETURN: u32 = 0x102;
const FIFO_READY: u32 = 1 << 1;
const FIFO_VALID: u32 = 1;
const FIFO_TIMEOUT_POLLS: usize = 100_000;
const FIFO_DEPTH: usize = 8;
const FIFO_HANDSHAKE_ATTEMPTS: usize = 8;
const FIFO_HANDSHAKE_TIMEOUT_MS: u64 = 250;
const CORE_STACK_SIZE: usize = 64 * 1024;
const WATCHDOG_ENABLE: u32 = 1 << 30;
#[allow(dead_code)]
const WATCHDOG_TRIGGER: u32 = 1 << 31;
const WATCHDOG_TICK_ENABLE: u32 = 1;
const WATCHDOG_TICK_CYCLES: u32 = 12;
const WATCHDOG_LOAD_MAX_MS: u32 = 16_777;
const PSM_WDSEL_RESET_BLOCKS: u32 = 0x01ff_fff3;
static WATCHDOG_LOAD_US: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
static RP2350_CORE1_RELEASE: AtomicU32 = AtomicU32::new(0);
static CORE1_READY: AtomicU32 = AtomicU32::new(0);

extern "C" {
    fn _start_secondary();
    fn trap_vector();
    static _stack_top: u8;
}

fn fifo_exchange(word: u32, deadline: u64) -> Option<u32> {
    if word == 0 {
        // The ROM may have left an initial zero or an old echo in our RX FIFO.
        for _ in 0..FIFO_DEPTH {
            if read_counter(MTIME) >= deadline {
                crate::println!("[SMP] flush deadline");
                return None;
            }
            if read32(FIFO_ST) & FIFO_VALID == 0 {
                break;
            }
            let _ = read32(FIFO_RD);
        }
        if read32(FIFO_ST) & FIFO_VALID != 0 {
            crate::println!("[SMP] flush limit");
            return None;
        }
        // SAFETY: Signal the ROM's event wait after freeing FIFO space.
        unsafe { asm!("slt x0, x0, x1") };
    }
    let mut sent = false;
    for _ in 0..FIFO_TIMEOUT_POLLS {
        if read_counter(MTIME) >= deadline {
            break;
        }
        if read32(FIFO_ST) & FIFO_READY != 0 {
            write32(FIFO_WR, word);
            // SAFETY: Hazard3 implements the SDK SEV primitive as
            // `slt x0, x0, x1`; operands and memory are not accessed.
            unsafe {
                asm!("fence iorw, iorw");
                asm!("slt x0, x0, x1");
            }
            sent = true;
            break;
        }
        core::hint::spin_loop();
    }
    if !sent {
        crate::println!("[SMP] send timeout");
        return None;
    }
    for _ in 0..FIFO_TIMEOUT_POLLS {
        if read_counter(MTIME) >= deadline {
            break;
        }
        if read32(FIFO_ST) & FIFO_VALID != 0 {
            return Some(read32(FIFO_RD));
        }
        core::hint::spin_loop();
    }
    crate::println!("[SMP] echo timeout");
    None
}

fn launch_secondary_hart() -> bool {
    let deadline = read_counter(MTIME)
        .saturating_add(Rp2350::timer_freq_hz() / 1_000 * FIFO_HANDSHAKE_TIMEOUT_MS);
    let stack_top = core::ptr::addr_of!(_stack_top) as usize;
    let sp_core1 = stack_top - CORE_STACK_SIZE;
    let vector_table = trap_vector as *const () as usize;
    let entry_core1 = _start_secondary as *const () as usize;
    RP2350_CORE1_RELEASE.store(0, Ordering::Release);
    CORE1_READY.store(0, Ordering::Relaxed);
    let sequence = [
        0,
        0,
        1,
        vector_table as u32,
        sp_core1 as u32,
        entry_core1 as u32,
    ];
    let mut step = 0;
    for _ in 0..sequence.len() * FIFO_HANDSHAKE_ATTEMPTS {
        if read_counter(MTIME) >= deadline {
            RP2350_CORE1_RELEASE.store(3, Ordering::Release);
            crate::println!("[SMP] handshake deadline: step={}", step);
            return false;
        }
        let word = sequence[step];
        let Some(echo) = fifo_exchange(word, deadline) else {
            RP2350_CORE1_RELEASE.store(3, Ordering::Release);
            crate::println!(
                "RP2350 core1 FIFO timeout: step={} word={:#x} status={:#x}",
                step,
                word,
                read32(FIFO_ST)
            );
            return false;
        };
        step = if echo == word { step + 1 } else { 0 };
        if step == sequence.len() {
            RP2350_CORE1_RELEASE.store(1, Ordering::Release);
            for _ in 0..10_000_000 {
                if CORE1_READY.load(Ordering::Acquire) == 1 {
                    crate::println!("[SMP] core1 online");
                    RP2350_CORE1_RELEASE.store(2, Ordering::Release);
                    return true;
                }
                if read_counter(MTIME) >= deadline {
                    break;
                }
                core::hint::spin_loop();
            }
            RP2350_CORE1_RELEASE.store(3, Ordering::Release);
            crate::println!("[SMP] core1 initialization timeout");
            return false;
        }
    }
    RP2350_CORE1_RELEASE.store(3, Ordering::Release);
    crate::println!(
        "RP2350 core1 FIFO resynchronization failed: step={} status={:#x}",
        step,
        read32(FIFO_ST)
    );
    false
}

pub struct Rp2350;

impl Rp2350 {
    pub(crate) fn await_core1_release() {
        CORE1_READY.store(1, Ordering::Release);
        for _ in 0..FIFO_TIMEOUT_POLLS {
            match RP2350_CORE1_RELEASE.load(Ordering::Acquire) {
                2 => return,
                3 => break,
                _ => core::hint::spin_loop(),
            }
        }
        // SAFETY: Disable this M-mode hart's interrupts before parking.
        unsafe { asm!("csrci mstatus, 8") };
        loop {
            // SAFETY: Global interrupts are disabled on this M-mode hart.
            unsafe { asm!("wfi") };
        }
    }

    pub(crate) fn watchdog_reason() -> u32 {
        read32(WATCHDOG + 0x08)
    }

    pub(crate) fn watchdog_stop() {
        write32(WATCHDOG, 0);
        WATCHDOG_LOAD_US.store(0, Ordering::Release);
    }
}

fn read32(address: usize) -> u32 {
    assert!(matches!(
        address,
        0x4004_8004
            | 0x4001_0038
            | 0x4001_0044
            | 0x4002_0008
            | 0x4007_0018
            | 0x4006_000c
            | 0x400d_8008
            | 0xd000_0050
            | 0xd000_0058
            | 0xd000_01b0
            | 0xd000_01b4
            | 0xd000_01b8
            | 0xd000_01bc
    ));
    // SAFETY: The checked address is an aligned, readable RP2350 register.
    unsafe { read_volatile(address as *const u32) }
}

fn write32(address: usize, value: u32) {
    assert!(matches!(
        address,
        0x4004_8000
            | 0x4004_800c
            | 0x4001_0030
            | 0x4001_0034
            | 0x4001_003c
            | 0x4001_0040
            | 0x4001_0048
            | 0x4001_004c
            | 0x4002_3000
            | 0x4002_8004
            | 0x4002_800c
            | 0x4002_80cc
            | 0x4002_8024
            | 0x4002_802c
            | 0x4003_8004
            | 0x4003_8008
            | 0x4003_8068
            | 0x4003_8014
            | 0x4003_8018
            | 0x4006_00a0
            | 0x4006_0084
            | 0x4006_000c
            | 0x4001_8008
            | 0x4010_8030
            | 0x4010_8034
            | 0x400d_8000
            | 0x400d_8004
            | 0xd000_0020
            | 0xd000_0038
            | 0xd000_0054
            | 0x4007_0000
            | 0x4007_0024
            | 0x4007_0028
            | 0x4007_002c
            | 0x4007_0030
            | 0x4007_0038
            | 0x4007_0044
            | 0xd000_01a0
            | 0xd000_01a4
            | 0xd000_01b8
            | 0xd000_01bc
    ));
    // SAFETY: The checked address is an aligned, writable RP2350 register.
    unsafe { write_volatile(address as *mut u32, value) }
}

fn read_counter(address: usize) -> u64 {
    loop {
        let high = read32(address + 4);
        let low = read32(address);
        if high == read32(address + 4) {
            return (u64::from(high) << 32) | u64::from(low);
        }
    }
}

impl PlatformHal for Rp2350 {
    #[cfg(not(test))]
    const SMP_SUPPORTED: bool = true;
    const UART_BASE: usize = UART;
    const UART_IRQ: u32 = UART_IRQ;
    const UART_SIZE: usize = 128;
    const PLATFORM_ID: u64 = 2;
    const PMP_MODE: u64 = 2;

    fn early_init() {
        const XOSC: usize = 0x4004_8000;
        const CLOCKS: usize = 0x4001_0000;
        const RESETS: usize = 0x4002_0000;
        let gpio_reset_bits = (1 << 9) | (1 << 6);
        write32(RESETS + 0x3000, gpio_reset_bits);
        while read32(RESETS + 8) & gpio_reset_bits != gpio_reset_bits {}
        write32(GPIO25_CTRL, 5);
        write32(SIO + 0x20, GPIO25_MASK);
        write32(GPIO25_PAD, 1 << 6);
        write32(SIO + 0x38, GPIO25_MASK);

        write32(XOSC + 0x0c, 47);
        write32(XOSC, 0x00fa_baa0);
        while read32(XOSC + 4) & (1 << 31) == 0 {}
        write32(CLOCKS + 0x34, 1 << 16);
        write32(CLOCKS + 0x30, 2);
        while read32(CLOCKS + 0x38) & 4 == 0 {}
        write32(CLOCKS + 0x40, 1 << 16);
        write32(CLOCKS + 0x3c, 0);
        while read32(CLOCKS + 0x44) & 1 == 0 {}
        write32(CLOCKS + 0x4c, 1 << 16);
        write32(CLOCKS + 0x48, 1 << 11);
        let i2c_reset_bit = 1 << 4;
        write32(RESETS + 0x3000, i2c_reset_bit);
        let mut i2c_ready = false;
        for _ in 0..FIFO_TIMEOUT_POLLS {
            if read32(RESETS + 8) & i2c_reset_bit != 0 {
                i2c_ready = true;
                break;
            }
            core::hint::spin_loop();
        }
        assert!(i2c_ready, "I2C0 reset timed out");
        write32(0x4006_0084, 0xacce_003b);
        let uart_reset_bit = 1 << 26;
        write32(RESETS + 0x3000, uart_reset_bit);
        while read32(RESETS + 8) & uart_reset_bit != uart_reset_bit {}
        write32(GPIO4_PAD, I2C_PAD_CONFIG);
        write32(GPIO5_PAD, I2C_PAD_CONFIG);
        write32(GPIO4_CTRL, 3);
        write32(GPIO5_CTRL, 3);
        write32(0x4002_8004, 2);
        write32(0x4002_800c, 2);
        write32(0x4003_8004, 0x50);
        write32(0x4003_8008, 0x50);
        write32(0x4006_00a0, 0xacce_0000 | 0x1b);
        write32(UART + 0x30, 0);
        write32(UART + 0x24, 6);
        write32(UART + 0x28, 33);
        write32(UART + 0x2c, 0x70);
        write32(UART + 0x44, 0x7ff);
        write32(UART + 0x38, 0);
        write32(UART + 0x30, 0x301);
        write32(GPIO_NSMASK0, read32(GPIO_NSMASK0) | GPIO25_MASK);
        write32(RISCV_SOFTIRQ, 0x300);
        // clk_sys is 12 MHz; no processor tick input has been configured.
        write32(MTIME_CTRL, MTIME_ENABLE_FULLSPEED);
    }

    fn debug_putc(byte: u8) {
        while read32(UART + 0x18) & 0x20 != 0 {}
        write32(UART, u32::from(byte));
    }

    fn timer_now_ticks() -> u64 {
        read_counter(MTIME)
    }

    #[cfg(test)]
    fn timer_deadline_ticks(hart: usize) -> u64 {
        assert!(hart < crate::cpu::MAX_HARTS);
        read_counter(MTIMECMP)
    }

    fn timer_set_next_ticks(hart: usize, deadline: u64) {
        assert!(hart < crate::cpu::MAX_HARTS);
        write32(MTIMECMP, u32::MAX);
        write32(MTIMECMP + 4, (deadline >> 32) as u32);
        write32(MTIMECMP, deadline as u32);
    }

    fn timer_freq_hz() -> u64 {
        12_000_000
    }

    #[cfg(not(test))]
    fn start_secondary() -> bool {
        launch_secondary_hart()
    }

    fn send_ipi(hart: usize) {
        assert!(hart < crate::cpu::MAX_HARTS);
        write32(RISCV_SOFTIRQ, 1 << hart);
    }

    fn clear_ipi(hart: usize) {
        assert!(hart < crate::cpu::MAX_HARTS);
        write32(RISCV_SOFTIRQ, 1 << (hart + 8));
    }

    fn irq_init() {
        // SAFETY: Hart 0 owns the Hazard3 interrupt CSRs and does not permit
        // nested M-mode interrupts; clear inherited enables before selecting UART0.
        unsafe {
            for window in 0..4usize {
                asm!("csrw 0xbe0, {}", in(reg) window);
            }
            asm!("csrw 0xbe5, zero");
            asm!("csrw 0xbe3, {}", in(reg) (8usize | (1 << 20)));
            asm!("csrs mie, {}", in(reg) (1usize << 11));
        }
    }

    fn irq_enable(irq: u32, enabled: bool) {
        assert_eq!(irq, UART_IRQ);
        let value = 2usize | if enabled { 1 << 17 } else { 0 };
        // SAFETY: Hart 0 owns this CSR; other IRQs in this window remain disabled.
        unsafe { asm!("csrw 0xbe0, {}", in(reg) value) };
    }

    fn irq_claim() -> Option<u32> {
        let next: usize;
        // SAFETY: This CSR reports the current hart's pending external IRQ.
        unsafe { asm!("csrr {}, 0xbe4", out(reg) next) };
        if next & (1 << 31) != 0 {
            None
        } else {
            let irq = ((next >> 2) & 0x1ff) as u32;
            assert_eq!(irq, UART_IRQ);
            Self::irq_enable(irq, false);
            Some(irq)
        }
    }

    fn irq_complete(irq: u32) {
        Self::irq_enable(irq, true);
    }

    fn watchdog_init(timeout_ms: u32) {
        assert!((1..=WATCHDOG_LOAD_MAX_MS).contains(&timeout_ms));
        write32(WATCHDOG, 0);
        write32(TICKS + 0x34, WATCHDOG_TICK_CYCLES);
        write32(TICKS + 0x30, WATCHDOG_TICK_ENABLE);
        write32(PSM + 0x08, PSM_WDSEL_RESET_BLOCKS);
        let load_us = timeout_ms * 1_000;
        WATCHDOG_LOAD_US.store(load_us, Ordering::Release);
        write32(WATCHDOG + 0x04, load_us);
        write32(WATCHDOG, WATCHDOG_ENABLE);
    }

    fn watchdog_kick() {
        let load_us = WATCHDOG_LOAD_US.load(Ordering::Acquire);
        if load_us != 0 {
            write32(WATCHDOG + 0x04, load_us);
        }
    }

    fn watchdog_reboot() -> ! {
        write32(WATCHDOG, WATCHDOG_TRIGGER);
        loop {
            // SAFETY: Watchdog reset is already requested; M-mode WFI waits if
            // this silicon revision does not immediately reset the core.
            unsafe { asm!("wfi") };
        }
    }

    fn boot_select() -> Result<(), super::BootSelectError> {
        type RomTableLookup = unsafe extern "C" fn(u32, u32) -> *const ();
        type RomReboot = unsafe extern "C" fn(u32, u32, u32, u32) -> i32;

        // SAFETY: RP2350 RISC-V exposes the ROM lookup entry as a halfword at
        // 0x7dfa; this aligned ROM address is readable from M-mode.
        let lookup_address =
            unsafe { read_volatile(ROM_TABLE_LOOKUP_ENTRY as *const u16) } as usize;
        if lookup_address == 0 {
            return Err(super::BootSelectError::Failed);
        }
        // SAFETY: The ROM halfword contains the documented RISC-V lookup entry.
        let lookup: RomTableLookup = unsafe { core::mem::transmute(lookup_address) };
        // SAFETY: The lookup entry is called with the RP2350 function-table
        // selector and RISC-V function flag documented by the boot ROM.
        let reboot_address = unsafe { lookup(ROM_FUNC_REBOOT, ROM_FUNC_RISCV) };
        if reboot_address.is_null() {
            return Err(super::BootSelectError::Failed);
        }
        // SAFETY: The 'RB' ROM function has the documented four-u32 reboot ABI.
        let reboot: RomReboot = unsafe { core::mem::transmute(reboot_address) };
        // SAFETY: M-mode calls the ROM reboot service with BOOTSEL and
        // NO_RETURN_ON_SUCCESS; zero params select the standard USB interfaces.
        let result = unsafe { reboot(REBOOT_BOOTSEL_NO_RETURN, 10, 0, 0) };
        if result == 0 {
            Ok(())
        } else {
            Err(super::BootSelectError::Failed)
        }
    }

    fn shutdown_ok() -> ! {
        loop {
            // SAFETY: WFI executes in M-mode without accessing Rust memory.
            unsafe { asm!("wfi") };
        }
    }

    fn shutdown_fail(_code: NonZeroU8) -> ! {
        Self::shutdown_ok()
    }
}
