use core::num::NonZeroU8;
use core::panic::PanicInfo;

#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    crate::println!("Kernel panic: {}", info);
    crate::power::shutdown_fail(NonZeroU8::MIN)
}
