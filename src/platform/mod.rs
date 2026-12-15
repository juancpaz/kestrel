use core::num::NonZeroU8;

mod qemu_virt;

pub use qemu_virt::QemuVirt as Platform;

pub trait PlatformHal {
    const UART_BASE: usize;
    const UART_IRQ: u32;

    fn early_init();
    fn debug_putc(byte: u8);
    fn timer_now_ticks() -> u64;
    fn timer_deadline_ticks() -> u64;
    fn timer_set_next_ticks(deadline: u64);
    fn timer_freq_hz() -> u64;
    fn irq_init();
    fn irq_enable(irq: u32, enabled: bool);
    fn irq_claim() -> Option<u32>;
    fn irq_complete(irq: u32);
    fn shutdown_ok() -> !;
    fn shutdown_fail(code: NonZeroU8) -> !;
}
