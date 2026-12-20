use core::num::NonZeroU8;

#[cfg(feature = "platform-qemu")]
mod qemu_virt;
#[cfg(feature = "platform-rp2350")]
mod rp2350;

#[cfg(feature = "platform-qemu")]
pub use qemu_virt::QemuVirt as Platform;
#[cfg(feature = "platform-rp2350")]
pub use rp2350::Rp2350 as Platform;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootSelectError {
    #[cfg(feature = "platform-qemu")]
    Unsupported,
    #[cfg(feature = "platform-rp2350")]
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct SystemInfo {
    pub architecture: u64,
    pub platform: u64,
    pub pmp_mode: u64,
    pub timer_frequency_hz: u64,
    pub max_tasks: u64,
    pub syscall_abi_version: u64,
    pub shell_protocol_version: u64,
    pub active_harts: u64,
    pub max_harts: u64,
    pub tick_hz: u64,
    pub total_ticks: u64,
    pub hart_total_ticks: [u64; crate::cpu::MAX_HARTS],
    pub hart_idle_ticks: [u64; crate::cpu::MAX_HARTS],
}

pub trait PlatformHal {
    #[cfg(not(test))]
    const SMP_SUPPORTED: bool;
    const UART_BASE: usize;
    const UART_IRQ: u32;
    const UART_SIZE: usize;
    const PLATFORM_ID: u64;
    const PMP_MODE: u64;

    fn early_init();
    fn debug_putc(byte: u8);
    fn timer_now_ticks() -> u64;
    #[cfg(test)]
    fn timer_deadline_ticks(hart: usize) -> u64;
    fn timer_set_next_ticks(hart: usize, deadline: u64);
    fn timer_freq_hz() -> u64;
    #[cfg(not(test))]
    fn start_secondary() -> bool;
    fn send_ipi(hart: usize);
    fn clear_ipi(hart: usize);
    fn irq_init();
    fn irq_enable(irq: u32, enabled: bool);
    fn irq_claim() -> Option<u32>;
    fn irq_complete(irq: u32);
    fn watchdog_init(timeout_ms: u32);
    fn watchdog_kick();
    #[allow(dead_code)]
    fn watchdog_reboot() -> !;
    fn boot_select() -> Result<(), BootSelectError>;
    fn shutdown_ok() -> !;
    fn shutdown_fail(code: NonZeroU8) -> !;
}
