use crate::platform::{Platform, PlatformHal};

pub const UART_IRQ: u32 = Platform::UART_IRQ;

pub fn init() {
    Platform::irq_init();
}

pub fn set_enabled(irq: u32, enabled: bool) {
    Platform::irq_enable(irq, enabled);
}

pub fn claim() -> Option<u32> {
    Platform::irq_claim()
}

pub fn complete(irq: u32) {
    Platform::irq_complete(irq);
}
