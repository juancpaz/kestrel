use crate::platform::{Platform, PlatformHal};
use core::num::NonZeroU8;

pub fn shutdown_ok() -> ! {
    Platform::shutdown_ok()
}

pub fn shutdown_fail(code: NonZeroU8) -> ! {
    Platform::shutdown_fail(code)
}
