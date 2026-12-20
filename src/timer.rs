use core::arch::asm;
#[cfg(test)]
use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{AtomicUsize, Ordering};

use crate::platform::{Platform, PlatformHal};
const MTIE: usize = 1 << 7;
const MSIE: usize = 1 << 3;
const MIE: usize = 1 << 3;

static TICKS: AtomicUsize = AtomicUsize::new(0);

#[cfg(test)]
static UART_INJECTION: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
static UART_INJECTION_DEFERRED: AtomicUsize = AtomicUsize::new(0);

#[cfg(test)]
pub fn inject_uart_on_next_tick(byte: u8) {
    assert_ne!(byte, 0);
    UART_INJECTION.store(byte as usize, Ordering::Release);
}

#[cfg(test)]
pub fn inject_uart_when_reader_waits(byte: u8) {
    assert_ne!(byte, 0);
    UART_INJECTION_DEFERRED.store(1, Ordering::Release);
    UART_INJECTION.store(byte as usize, Ordering::Release);
}

#[cfg(test)]
pub fn allow_uart_injection() {
    UART_INJECTION_DEFERRED.store(0, Ordering::Release);
}

pub fn time() -> u64 {
    Platform::timer_now_ticks()
}

fn schedule_after(hart: usize, interval: u64) {
    Platform::timer_set_next_ticks(hart, time().saturating_add(interval));
}

pub fn scheduler_quantum_ticks() -> u64 {
    (Platform::timer_freq_hz() / 100).max(1)
}

pub fn timer_freq_hz() -> u64 {
    Platform::timer_freq_hz()
}

pub fn program_deadline(hart: usize, deadline: u64) {
    Platform::timer_set_next_ticks(hart, deadline);
}

#[cfg(not(test))]
pub fn init() {
    init_hart(crate::cpu::hart_id());
}

pub fn init_hart(hart: usize) {
    schedule_after(hart, Platform::timer_freq_hz() / 2);
    enable_hart_interrupts();
}

pub fn enable_hart_interrupts() {
    // SAFETY: The timer and per-hart trap vector are initialized before
    // enabling these M-mode interrupt bits on the current hart.
    unsafe {
        asm!("csrs mie, {}", in(reg) (MTIE | MSIE));
        asm!("csrs mstatus, {}", in(reg) MIE);
    }
}

pub struct SavedTimer {
    #[cfg(test)]
    compare: u64,
    #[cfg(test)]
    enabled: bool,
    #[cfg(test)]
    hart: usize,
}

pub fn start_scheduler_timer(hart: usize) -> (SavedTimer, u64) {
    #[cfg(test)]
    let mie: usize;
    #[cfg(test)]
    let compare = Platform::timer_deadline_ticks(hart);
    #[cfg(test)]
    // SAFETY: The kernel reads its own M-mode interrupt-enable CSR.
    unsafe {
        asm!("csrr {}, mie", out(reg) mie)
    };
    let deadline = time().saturating_add(scheduler_quantum_ticks());
    program_deadline(hart, deadline);
    // SAFETY: A comparator deadline has been installed before enabling MTIE.
    unsafe { asm!("csrs mie, {}", in(reg) MTIE) };
    (
        SavedTimer {
            #[cfg(test)]
            compare,
            #[cfg(test)]
            enabled: mie & MTIE != 0,
            #[cfg(test)]
            hart,
        },
        deadline,
    )
}

#[cfg(test)]
pub fn restore_timer(saved: SavedTimer) {
    // SAFETY: M-mode owns mie and the comparator; MTIE is disabled while
    // restoring the previously saved comparator and enable state.
    unsafe {
        asm!("csrc mie, {}", in(reg) MTIE);
        Platform::timer_set_next_ticks(saved.hart, saved.compare);
        if saved.enabled {
            asm!("csrs mie, {}", in(reg) MTIE);
        }
    }
}

#[cfg(test)]
pub fn ticks() -> usize {
    TICKS.load(Ordering::Acquire)
}

#[cfg(test)]
pub fn arm_test_interrupt() {
    // SAFETY: Tests install the trap vector before enabling the M-mode timer.
    unsafe {
        Platform::timer_set_next_ticks(0, time().wrapping_add(1_000));
        asm!("csrs mie, {}", in(reg) MTIE);
    }
}

#[cfg(test)]
pub fn disarm_test_interrupt() {
    // SAFETY: Clearing MTIE is an M-mode CSR operation with no memory operands.
    unsafe { asm!("csrc mie, {}", in(reg) MTIE) };
}

pub fn handle_interrupt() {
    crate::cpu::record_tick(crate::cpu::hart_id());
    #[cfg(test)]
    {
        let byte = UART_INJECTION.load(Ordering::Acquire);
        if byte != 0 && UART_INJECTION_DEFERRED.load(Ordering::Acquire) == 0 {
            // SAFETY: QEMU virt maps these byte-wide NS16550A registers.
            let ier = unsafe { read_volatile((Platform::UART_BASE + 1) as *const u8) };
            // SAFETY: MCR is a byte-wide register in the same UART mapping.
            let mcr = unsafe { read_volatile((Platform::UART_BASE + 4) as *const u8) };
            if ier & 1 != 0 && mcr & 16 != 0 {
                UART_INJECTION.store(0, Ordering::Release);
                // SAFETY: UART loopback is enabled and THR is a byte-wide MMIO register.
                unsafe { write_volatile(Platform::UART_BASE as *mut u8, byte as u8) };
            }
        }
    }
    if !crate::scheduler::active() {
        schedule_after(crate::cpu::hart_id(), Platform::timer_freq_hz() / 2);
    }
    let next = TICKS.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    if next <= 3 && !crate::scheduler::active() {
        #[cfg(test)]
        // SAFETY: MCR is a byte-wide NS16550A register mapped by QEMU virt.
        if unsafe { read_volatile((Platform::UART_BASE + 4) as *const u8) } & 16 != 0 {
            return;
        }
        crate::println!("Timer tick {}", next);
    }
}
