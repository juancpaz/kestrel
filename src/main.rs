#![cfg_attr(not(kani), no_std)]
#![cfg_attr(not(kani), no_main)]
#![cfg_attr(not(kani), feature(custom_test_frameworks))]
#![cfg_attr(not(kani), test_runner(crate::test_runner))]
#![cfg_attr(not(kani), reexport_test_harness_main = "test_main")]
#![cfg_attr(kani, allow(dead_code))]

#[cfg(not(kani))]
#[macro_use]
mod arch;
#[cfg(not(kani))]
mod boot;
mod cap;
#[cfg(not(kani))]
mod console;
mod cpu;
mod ipc;
#[cfg(not(kani))]
mod panic;
#[cfg(not(kani))]
mod platform;
#[cfg(kani)]
mod platform {
    pub struct Platform;

    pub trait PlatformHal {
        #[cfg(not(test))]
        const SMP_SUPPORTED: bool;
        const UART_BASE: usize;
        const UART_SIZE: usize;
        #[cfg(not(test))]
        fn start_secondary() -> bool;
        fn send_ipi(hart: usize);
        fn clear_ipi(hart: usize);
        fn watchdog_kick();
        fn watchdog_reboot() -> !;
        #[cfg(test)]
        fn timer_deadline_ticks(hart: usize) -> u64;
        fn timer_set_next_ticks(hart: usize, deadline: u64);
    }

    impl PlatformHal for Platform {
        #[cfg(not(test))]
        const SMP_SUPPORTED: bool = false;
        const UART_BASE: usize = 0;
        const UART_SIZE: usize = 8;
        #[cfg(not(test))]
        fn start_secondary() -> bool {
            false
        }
        fn send_ipi(_hart: usize) {}
        fn clear_ipi(_hart: usize) {}
        fn watchdog_kick() {}
        fn watchdog_reboot() -> ! {
            loop {}
        }
        #[cfg(test)]
        fn timer_deadline_ticks(_hart: usize) -> u64 {
            0
        }
        fn timer_set_next_ticks(_hart: usize, _deadline: u64) {}
    }
}
#[cfg(not(kani))]
mod plic;
#[cfg(any(not(feature = "platform-rp2350"), kani))]
mod pmp;
#[cfg(all(feature = "platform-rp2350", not(kani)))]
#[path = "pmp_rp2350.rs"]
mod pmp;
#[cfg(not(kani))]
pub mod power;
mod scheduler;
pub mod sync;
pub mod task;
#[cfg(not(kani))]
mod timer;
#[cfg(not(kani))]
mod trap;
#[cfg(kani)]
mod trap {
    pub(crate) struct TrapFrame {
        pub registers: [usize; 32],
    }

    pub fn assert_ready() {}

    pub fn finish_user_task(_frame: &mut TrapFrame, _result: usize, _detail: usize) {}
}
#[cfg(not(kani))]
mod user;
#[cfg(not(kani))]
mod user_gpio;
#[cfg(kani)]
mod plic {
    pub const UART_IRQ: u32 = 10;

    pub fn claim() -> Option<u32> {
        None
    }

    pub fn complete(_irq: u32) {}

    pub fn set_enabled(_irq: u32, _enabled: bool) {}
}
#[cfg(kani)]
mod timer {
    pub struct SavedTimer;

    pub fn allow_uart_injection() {}

    pub fn handle_interrupt() {}

    pub fn program_deadline(_hart: usize, _deadline: u64) {}

    pub fn restore_timer(_saved: SavedTimer) {}

    pub fn scheduler_quantum_ticks() -> u64 {
        1
    }

    pub fn timer_freq_hz() -> u64 {
        1_000
    }

    pub fn start_scheduler_timer(_hart: usize) -> (SavedTimer, u64) {
        (SavedTimer, 1)
    }

    pub fn time() -> u64 {
        0
    }
}
#[cfg(kani)]
mod user {
    use crate::task::TaskResult;

    /// # Safety
    ///
    /// This model replaces the hardware context transition. Callers must still
    /// satisfy the real implementation's entry, stack, PMP and trap preconditions.
    pub unsafe fn run_context(_entry: usize, _stack: usize) -> TaskResult {
        TaskResult {
            cause: 0,
            detail: 0,
        }
    }
}
#[cfg(not(kani))]
mod user_i2c;
#[cfg(all(test, not(kani)))]
mod user_ipc_tests;
#[cfg(all(not(test), not(kani)))]
mod user_shell;
#[cfg(not(kani))]
mod user_storage;
#[cfg(not(kani))]
mod user_uart;

#[cfg(not(kani))]
use crate::platform::{Platform, PlatformHal};
#[cfg(not(kani))]
pub(crate) use console::{print, println};

#[cfg(all(not(test), not(kani)))]
use core::arch::asm;

#[cfg(not(kani))]
#[no_mangle]
pub extern "C" fn kmain(hart: usize, stack_top: usize) -> ! {
    assert_eq!(hart, 0, "primary kernel entry must run on hart 0");
    cpu::init(hart, stack_top);
    Platform::early_init();
    Platform::watchdog_init(2_000);
    #[cfg(test)]
    {
        test_main();
        panic!("test runner returned");
    }

    #[cfg(not(kani))]
    #[no_mangle]
    extern "C" fn ksecondary_main(hart: usize, stack_top: usize) -> ! {
        cpu::init(hart, stack_top);
        trap::init_hart(hart);
        pmp::init();
        scheduler::run_secondary()
    }

    #[cfg(not(test))]
    run_demo()
}

#[cfg(kani)]
fn main() {}

#[cfg(all(not(test), not(kani)))]
fn run_demo() -> ! {
    let mhartid: usize;
    let misa: usize;
    // SAFETY: Boot enters this function on hart 0 in M-mode, which can read
    // these architectural CSRs without accessing memory.
    unsafe {
        asm!("csrr {}, mhartid", out(reg) mhartid);
        asm!("csrr {}, misa", out(reg) misa);
    }

    print!("Kestrel microkernel booting\n");
    println!("mhartid: {:#x}", mhartid);
    println!("misa: {:#x}", misa);

    trap::init();
    plic::init();
    timer::init();

    pmp::init();
    let result = user::run(user::user_demo as *const () as usize);
    assert_eq!(
        result,
        user::UserResult {
            cause: 0,
            detail: 0
        }
    );

    use crate::cap::{CSpace, CapObject, CapRights, Capability};
    let mut server_caps = CSpace::EMPTY;
    server_caps.slots[1] = Capability::new(
        CapObject::TaskEndpoint(1),
        CapRights::SEND.union(CapRights::RECV),
    );
    server_caps.slots[4] = Capability::new(CapObject::Irq(plic::UART_IRQ), CapRights::IRQ_CLAIM);
    let mut gpio_caps = CSpace::EMPTY;
    gpio_caps.slots[1] = Capability::new(
        CapObject::TaskEndpoint(1),
        CapRights::SEND.union(CapRights::RECV),
    );
    gpio_caps.slots[2] = Capability::new(
        CapObject::TaskEndpoint(4),
        CapRights::SEND.union(CapRights::RECV),
    );
    let mut shell_caps = CSpace::EMPTY;
    shell_caps.slots[0] = Capability::new(
        CapObject::TaskEndpoint(0),
        CapRights::SEND.union(CapRights::RECV),
    );
    shell_caps.slots[1] = Capability::new(CapObject::TaskEndpoint(2), CapRights::RECV);
    shell_caps.slots[2] = Capability::new(
        CapObject::FaultTrigger,
        CapRights::SEND.union(CapRights::RECV),
    );
    shell_caps.slots[3] = Capability::new(
        CapObject::TaskEndpoint(5),
        CapRights::SEND.union(CapRights::RECV),
    );
    shell_caps.slots[4] = Capability::new(
        CapObject::TaskEndpoint(2),
        CapRights::SEND.union(CapRights::RECV),
    );
    shell_caps.slots[5] = Capability::new(
        CapObject::SysInfo,
        CapRights::SYSINFO.union(CapRights::REBOOT),
    );
    shell_caps.slots[6] = Capability::new(
        CapObject::TaskEndpoint(3),
        CapRights::SEND
            .union(CapRights::RECV)
            .union(CapRights::GRANT),
    );
    shell_caps.slots[7] = Capability::new(
        CapObject::TaskEndpoint(4),
        CapRights::SEND.union(CapRights::RECV),
    );
    shell_caps.slots[8] = Capability::new(
        CapObject::TaskEndpoint(6),
        CapRights::SEND.union(CapRights::RECV),
    );
    let mut fault_caps = CSpace::EMPTY;
    fault_caps.slots[1] = Capability::new(CapObject::TaskEndpoint(1), CapRights::RECV);
    let mut worker_caps = CSpace::EMPTY;
    worker_caps.slots[1] = Capability::new(
        CapObject::TaskEndpoint(1),
        CapRights::SEND.union(CapRights::RECV),
    );
    worker_caps.slots[2] = Capability::new(
        CapObject::TaskEndpoint(3),
        CapRights::SEND.union(CapRights::RECV),
    );
    let mut i2c_caps = CSpace::EMPTY;
    i2c_caps.slots[1] = Capability::new(
        CapObject::TaskEndpoint(1),
        CapRights::SEND.union(CapRights::RECV),
    );
    let mut storage_caps = CSpace::EMPTY;
    storage_caps.slots[1] = Capability::new(
        CapObject::TaskEndpoint(1),
        CapRights::SEND.union(CapRights::RECV),
    );

    #[cfg(feature = "platform-rp2350")]
    {
        let reason = Platform::watchdog_reason();
        if reason & 0x3 != 0 {
            println!("[WD] reason={:#x}", reason);
        }
    }
    scheduler::run_smp(&[
        task::TaskSpec {
            entry: user_uart::uart_server_task as *const () as usize,
            priority: 2,
            mmio: Some(task::MmioRegion::UART),
            owned_irq: Some(plic::UART_IRQ),
            cpu_budget_ticks: None,
            cspace: server_caps,
        },
        task::TaskSpec {
            entry: user_shell::shell_task as *const () as usize,
            priority: 1,
            mmio: None,
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: shell_caps,
        },
        task::TaskSpec {
            entry: user_shell::fault_task as *const () as usize,
            priority: 1,
            mmio: None,
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: fault_caps,
        },
        task::TaskSpec {
            entry: user_gpio::gpio_server_task as *const () as usize,
            priority: 2,
            mmio: if cfg!(feature = "platform-rp2350") {
                Some(task::MmioRegion::GPIO)
            } else {
                None
            },
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: gpio_caps,
        },
        task::TaskSpec {
            entry: user_gpio::demo_worker_task as *const () as usize,
            priority: 0,
            mmio: None,
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: worker_caps,
        },
        task::TaskSpec {
            entry: user_i2c::i2c_server_task as *const () as usize,
            priority: 2,
            mmio: if cfg!(feature = "platform-rp2350") {
                Some(task::MmioRegion::I2C)
            } else {
                None
            },
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: i2c_caps,
        },
        task::TaskSpec {
            entry: user_storage::storage_server_task as *const () as usize,
            priority: 1,
            mmio: None,
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: storage_caps,
        },
    ])
}

#[cfg(all(test, not(kani)))]
trait Testable {
    fn run(&self);
}

#[cfg(all(test, not(kani)))]
impl<T: Fn()> Testable for T {
    fn run(&self) {
        print!(".");
        self();
        println!("[ok]");
    }
}

#[cfg(all(test, not(kani)))]
fn test_runner(tests: &[&dyn Testable]) -> ! {
    println!("Running {} tests", tests.len());
    trap::init();
    plic::init();
    pmp::init();
    for test in tests {
        test.run();
    }
    power::shutdown_ok()
}

#[cfg(all(test, not(kani)))]
mod tests {
    use core::arch::asm;
    use core::ptr::addr_of;
    use core::sync::atomic::{AtomicUsize, Ordering};

    static BSS_VALUE: AtomicUsize = AtomicUsize::new(0);

    extern "C" {
        static _text_start: u8;
        static _text_end: u8;
        static _rodata_start: u8;
        static _rodata_end: u8;
        static _data_end: u8;
        static _bss_start: u8;
        static _bss_end: u8;
        static _data_start: u8;
        static _kernel_end: u8;
        static _user_start: u8;
        static _user_code_end: u8;
        static _user_data_start: u8;
        static _user_end: u8;
    }

    #[test_case]
    fn memory_boundaries_are_page_aligned() {
        let boundaries = [
            addr_of!(_text_start) as usize,
            addr_of!(_text_end) as usize,
            addr_of!(_rodata_start) as usize,
            addr_of!(_rodata_end) as usize,
            addr_of!(_data_start) as usize,
            addr_of!(_data_end) as usize,
            addr_of!(_bss_start) as usize,
            addr_of!(_bss_end) as usize,
            addr_of!(_kernel_end) as usize,
            addr_of!(_user_start) as usize,
            addr_of!(_user_code_end) as usize,
            addr_of!(_user_end) as usize,
        ];
        assert_eq!(boundaries[0], 0x8000_0000);
        assert!(boundaries
            .iter()
            .all(|address| address.is_multiple_of(4096)));
        assert!(boundaries[9].is_multiple_of(32768));
        assert!(boundaries.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!(addr_of!(_user_data_start) as usize, boundaries[10]);
        assert_eq!(boundaries[10] - boundaries[9], 32768);
        assert_eq!(
            boundaries[11] - boundaries[10],
            crate::pmp::TASK_MEMORY_SIZE
        );
    }

    #[test_case]
    fn boot_hart_id_is_zero() {
        let mhartid: usize;
        // SAFETY: The test runner executes on the boot hart in M-mode.
        unsafe { asm!("csrr {}, mhartid", out(reg) mhartid) };
        assert_eq!(mhartid, 0);
    }

    #[test_case]
    fn clint_time_advances() {
        let start = crate::timer::time();
        for _ in 0..1_000_000 {
            if crate::timer::time() > start {
                return;
            }
        }
        panic!("CLINT mtime did not advance");
    }

    #[test_case]
    fn bss_is_zeroed_and_writable() {
        let address = addr_of!(BSS_VALUE) as usize;
        let start = addr_of!(_bss_start) as usize;
        let end = addr_of!(_bss_end) as usize;
        assert!(address >= start && address + core::mem::size_of_val(&BSS_VALUE) <= end);
        assert_eq!(BSS_VALUE.load(Ordering::Relaxed), 0);
        BSS_VALUE.store(40, Ordering::Relaxed);
        assert_eq!(BSS_VALUE.fetch_add(2, Ordering::Relaxed), 40);
        assert_eq!(BSS_VALUE.load(Ordering::Relaxed), 42);
    }

    #[test_case]
    fn user_syscalls_exit_cleanly() {
        let result = crate::user::run(crate::user::user_demo as *const () as usize);
        assert_eq!(
            result,
            crate::user::UserResult {
                cause: 0,
                detail: 0
            }
        );
    }

    #[test_case]
    fn user_cannot_read_kernel_or_uart() {
        let kernel = crate::user::run(crate::user::user_read_kernel as *const () as usize);
        assert_eq!(kernel.cause, 5);
        assert_eq!(kernel.detail, addr_of!(_data_start) as usize);
        let uart = crate::user::run(crate::user::user_read_uart as *const () as usize);
        assert_eq!(
            uart,
            crate::user::UserResult {
                cause: 5,
                detail: crate::task::MmioRegion::UART.start
            }
        );
    }

    #[test_case]
    fn user_cannot_read_storage_task_memory() {
        let result = crate::user::run(crate::user::user_read_storage as *const () as usize);
        assert_eq!(result.cause, 5);
        assert_eq!(result.detail, crate::pmp::task_range(6).0);
        let report = crate::scheduler::run(&[
            ipc_spec(crate::user::user_demo, 1),
            ipc_spec(crate::user::user_read_storage, 2),
        ]);
        let result = report.tasks[1].unwrap().result.unwrap();
        assert_eq!(result.cause, 5);
        assert_eq!(result.detail, crate::pmp::task_range(6).0);
    }

    #[test_case]
    fn user_code_and_data_obey_w_x() {
        let write = crate::user::run(crate::user::user_write_code as *const () as usize);
        assert_eq!(write.cause, 7);
        assert_eq!(write.detail, crate::user::user_demo as *const () as usize);
        let execute = crate::user::run(crate::user::user_execute_data as *const () as usize);
        assert_eq!(execute.cause, 1);
        assert_eq!(execute.detail, addr_of!(_user_data_start) as usize);
    }

    #[test_case]
    fn user_registers_and_trap_stack_are_isolated() {
        for _ in 0..2 {
            let result = crate::user::run(crate::user::user_check_registers as *const () as usize);
            assert_eq!(
                result,
                crate::user::UserResult {
                    cause: 0,
                    detail: 0
                }
            );
        }
    }

    #[test_case]
    fn user_timer_interrupt_returns_to_user() {
        let before = crate::timer::ticks();
        crate::timer::arm_test_interrupt();
        let result = crate::user::run(crate::user::user_wait_for_timer as *const () as usize);
        crate::timer::disarm_test_interrupt();
        assert_eq!(
            result,
            crate::user::UserResult {
                cause: 0,
                detail: 0
            }
        );
        assert_eq!(crate::timer::ticks(), before + 1);
    }

    #[test_case]
    fn scheduler_sleep_wakes_at_deadline_and_restores_priority() {
        let report = crate::scheduler::run(&[
            crate::task::TaskSpec {
                entry: crate::user::user_sleep_high as *const () as usize,
                priority: 9,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
            crate::task::TaskSpec {
                entry: crate::user::user_sleep_low as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
        ]);
        let high = report.tasks[0].unwrap();
        let low = report.tasks[1].unwrap();
        assert_eq!(high.state, crate::task::TaskState::Terminated);
        assert_eq!(low.state, crate::task::TaskState::Terminated);
        assert_eq!(high.result.unwrap().cause, 0);
        assert!(
            (200_000..400_000).contains(&high.result.unwrap().detail),
            "sleep elapsed ticks: {}",
            high.result.unwrap().detail
        );
        assert_eq!(low.result.unwrap().detail, 42);
        assert!(report.trace().iter().any(|event| {
            event.from == 1
                && event.to == 0
                && matches!(
                    event.reason,
                    crate::scheduler::SwitchReason::Timer | crate::scheduler::SwitchReason::Wake
                )
        }));
    }

    #[test_case]
    fn receive_timeout_expires_without_a_message() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};

        let mut receiver = ipc_spec(crate::user::user_receive_timeout, 9);
        receiver.cspace = CSpace::EMPTY;
        receiver.cspace.slots[0] = Capability::new(CapObject::TaskEndpoint(1), CapRights::RECV);
        let sender = crate::task::TaskSpec {
            entry: crate::user::user_sleep_high as *const () as usize,
            priority: 1,
            mmio: None,
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: CSpace::EMPTY,
        };
        let report = crate::scheduler::run(&[receiver, sender]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
        let sender = report.tasks[1].unwrap();
        assert_eq!(sender.state, crate::task::TaskState::Terminated);
        assert_eq!(sender.result.unwrap().cause, 0);
    }

    #[test_case]
    fn send_timeout_expires_without_delivery() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};

        let mut sender = ipc_spec(crate::user::user_send_timeout, 9);
        sender.cspace = CSpace::EMPTY;
        sender.cspace.slots[0] = Capability::new(CapObject::TaskEndpoint(1), CapRights::SEND);
        let mut receiver = ipc_spec(crate::user::user_send_timeout_receiver, 1);
        receiver.cspace = CSpace::EMPTY;
        receiver.cspace.slots[0] = Capability::new(CapObject::TaskEndpoint(0), CapRights::RECV);
        let report = crate::scheduler::run(&[sender, receiver]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
        assert_success(report.tasks[1]);
    }

    #[test_case]
    fn storage_rejects_unauthorized_sender() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};

        let mut sender = ipc_spec(crate::user_storage::storage_unauthorized_test_client, 9);
        sender.cspace = CSpace::EMPTY;
        sender.cspace.slots[0] = Capability::new(CapObject::TaskEndpoint(6), CapRights::SEND);
        let mut shell = ipc_spec(crate::user::user_sleep_high, 1);
        shell.cspace = CSpace::EMPTY;
        let mut storage = ipc_spec(crate::user_storage::storage_server_task, 2);
        storage.cspace = CSpace::EMPTY;
        storage.cspace.slots[1] = Capability::new(
            CapObject::TaskEndpoint(1),
            CapRights::SEND.union(CapRights::RECV),
        );
        let spare = ipc_spec(crate::user::user_demo, 1);
        let report = crate::scheduler::run(&[sender, shell, spare, spare, spare, spare, storage]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
        assert_success(report.tasks[6]);
    }

    #[test_case]
    fn storage_wraps_log_through_user_ipc() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};

        let spare = ipc_spec(crate::user::user_demo, 1);
        let mut client = ipc_spec(crate::user_storage::storage_ring_test_client, 1);
        client.cspace = CSpace::EMPTY;
        client.cspace.slots[6] = Capability::new(
            CapObject::TaskEndpoint(6),
            CapRights::SEND.union(CapRights::RECV),
        );
        let mut storage = ipc_spec(crate::user_storage::storage_server_task, 2);
        storage.cspace = CSpace::EMPTY;
        storage.cspace.slots[1] = Capability::new(
            CapObject::TaskEndpoint(1),
            CapRights::SEND.union(CapRights::RECV),
        );
        let report = crate::scheduler::run(&[spare, client, spare, spare, spare, spare, storage]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[1]);
        assert_success(report.tasks[6]);
    }

    #[test_case]
    fn scheduler_sleep_zero_yields_without_blocking() {
        let report = crate::scheduler::run(&[
            crate::task::TaskSpec {
                entry: crate::user::user_sleep_zero_alpha as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
            crate::task::TaskSpec {
                entry: crate::user::user_sleep_zero_beta as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
        ]);
        assert_eq!(
            report.trace()[0],
            crate::scheduler::TraceEvent {
                from: 0,
                to: 1,
                reason: crate::scheduler::SwitchReason::Yield,
            }
        );
        assert_eq!(report.tasks[0].unwrap().result.unwrap().detail, 1);
        assert_eq!(report.tasks[1].unwrap().result.unwrap().detail, 2);
    }

    #[test_case]
    fn scheduler_cpu_budget_allows_lower_priority_task_to_progress() {
        let report = crate::scheduler::run(&[
            crate::task::TaskSpec {
                entry: crate::user::user_budget_high as *const () as usize,
                priority: 9,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: Some(1),
                cspace: crate::cap::CSpace::EMPTY,
            },
            crate::task::TaskSpec {
                entry: crate::user::user_budget_low as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
        ]);
        assert_eq!(
            report.tasks[0].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 0,
                detail: 0,
            })
        );
        assert_eq!(
            report.tasks[1].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 0,
                detail: 77,
            })
        );
        assert!(
            report.trace().contains(&crate::scheduler::TraceEvent {
                from: 0,
                to: 1,
                reason: crate::scheduler::SwitchReason::Timer,
            }),
            "unexpected scheduler trace: {:?}",
            report.trace()
        );
    }

    #[test_case]
    fn user_errors_do_not_terminate_kernel() {
        let syscall = crate::user::run(crate::user::user_unknown_syscall as *const () as usize);
        assert_eq!(
            syscall,
            crate::user::UserResult {
                cause: usize::MAX,
                detail: 99
            }
        );
        let illegal = crate::user::run(crate::user::user_illegal_instruction as *const () as usize);
        assert_eq!(
            illegal,
            crate::user::UserResult {
                cause: usize::MAX,
                detail: 2
            }
        );
    }

    fn assert_trace(report: &crate::scheduler::Report, expected: &[crate::scheduler::TraceEvent]) {
        assert!(report
            .trace()
            .iter()
            .filter(|event| event.reason != crate::scheduler::SwitchReason::Timer)
            .eq(expected.iter()));
    }

    fn assert_success(task: Option<crate::task::Task>) {
        let task = task.expect("task missing from report");
        assert_eq!(task.state, crate::task::TaskState::Terminated);
        assert_eq!(
            task.result,
            Some(crate::task::TaskResult {
                cause: 0,
                detail: 0
            })
        );
    }

    #[test_case]
    fn scheduler_round_robin_yields() {
        let report = crate::scheduler::run(&[
            crate::task::TaskSpec {
                entry: crate::user::task_alpha as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
            crate::task::TaskSpec {
                entry: crate::user::task_beta as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
        ]);
        use crate::scheduler::{SwitchReason, TraceEvent};
        assert_trace(
            &report,
            &[
                TraceEvent {
                    from: 0,
                    to: 1,
                    reason: SwitchReason::Yield,
                },
                TraceEvent {
                    from: 1,
                    to: 0,
                    reason: SwitchReason::Yield,
                },
                TraceEvent {
                    from: 0,
                    to: 1,
                    reason: SwitchReason::Exit,
                },
            ],
        );
        assert_success(report.tasks[0]);
        assert_success(report.tasks[1]);
    }

    #[test_case]
    fn scheduler_runs_higher_priority_first() {
        let report = crate::scheduler::run(&[
            crate::task::TaskSpec {
                entry: crate::user::task_alpha as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
            crate::task::TaskSpec {
                entry: crate::user::task_beta as *const () as usize,
                priority: 9,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
        ]);
        assert_trace(
            &report,
            &[crate::scheduler::TraceEvent {
                from: 1,
                to: 0,
                reason: crate::scheduler::SwitchReason::Exit,
            }],
        );
        assert_success(report.tasks[0]);
        assert_success(report.tasks[1]);
    }

    #[test_case]
    fn scheduler_timer_preempts_and_restores_context() {
        let report = crate::scheduler::run(&[
            crate::task::TaskSpec {
                entry: crate::user::user_preempt_alpha as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
            crate::task::TaskSpec {
                entry: crate::user::user_preempt_beta as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
        ]);
        assert!(report.trace().contains(&crate::scheduler::TraceEvent {
            from: 0,
            to: 1,
            reason: crate::scheduler::SwitchReason::Timer,
        }));
        assert_success(report.tasks[0]);
        assert_success(report.tasks[1]);
    }

    #[test_case]
    fn scheduler_isolates_task_stacks() {
        let report = crate::scheduler::run(&[
            crate::task::TaskSpec {
                entry: crate::user::user_isolation_alpha as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
            crate::task::TaskSpec {
                entry: crate::user::user_isolation_beta as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
        ]);
        assert_success(report.tasks[0]);
        let alpha = report.tasks[0].unwrap();
        let beta = report.tasks[1].unwrap();
        assert!(alpha.memory_end <= beta.memory_start);
        assert_eq!(beta.state, crate::task::TaskState::Terminated);
        assert_eq!(
            beta.result,
            Some(crate::task::TaskResult {
                cause: 5,
                detail: alpha.memory_end - 16
            })
        );
    }

    #[test_case]
    fn scheduler_rejects_writes_to_other_task_stack() {
        let report = crate::scheduler::run(&[
            crate::task::TaskSpec {
                entry: crate::user::user_isolation_alpha_write as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
            crate::task::TaskSpec {
                entry: crate::user::user_isolation_beta_owner as *const () as usize,
                priority: 1,
                mmio: None,
                owned_irq: None,
                cpu_budget_ticks: None,
                cspace: crate::cap::CSpace::EMPTY,
            },
        ]);
        let alpha = report.tasks[0].unwrap();
        let beta = report.tasks[1].unwrap();
        assert_eq!(
            alpha.result,
            Some(crate::task::TaskResult {
                cause: 7,
                detail: beta.memory_end - 16
            })
        );
        assert_success(Some(beta));
    }

    #[test_case]
    fn scheduler_supports_max_tasks() {
        let spec = crate::task::TaskSpec {
            entry: crate::user::user_check_registers as *const () as usize,
            priority: 1,
            mmio: None,
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: crate::cap::CSpace::EMPTY,
        };
        let report = crate::scheduler::run(&[spec; crate::task::MAX_TASKS]);
        for task in report.tasks {
            assert_success(task);
        }
    }

    fn ipc_spec(entry: unsafe extern "C" fn(), priority: u8) -> crate::task::TaskSpec {
        crate::task::TaskSpec {
            entry: entry as *const () as usize,
            priority,
            mmio: None,
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: crate::cap::test_cspace(),
        }
    }

    #[test_case]
    fn task_info_checks_authorization_slots_and_unaligned_copy() {
        let denied = crate::scheduler::run(&[ipc_spec(crate::user::user_task_info_denied, 1)]);
        assert_success(denied.tasks[0]);

        let mut allowed = ipc_spec(crate::user::user_task_info_valid, 1);
        allowed.cspace.slots[5] = crate::cap::Capability::new(
            crate::cap::CapObject::SysInfo,
            crate::cap::CapRights::SYSINFO,
        );
        let report = crate::scheduler::run(&[allowed]);
        assert_success(report.tasks[0]);
    }

    #[test_case]
    fn task_info_rejects_overflow_and_cross_region_destinations() {
        for (entry, expected_address) in [
            (
                crate::user::user_task_info_invalid_address as unsafe extern "C" fn(),
                Some(usize::MAX),
            ),
            (crate::user::user_task_info_kernel_address, Some(0x80000000)),
            (crate::user::user_task_info_crossing_boundary, None),
        ] {
            let mut spec = ipc_spec(entry, 1);
            spec.cspace.slots[5] = crate::cap::Capability::new(
                crate::cap::CapObject::SysInfo,
                crate::cap::CapRights::SYSINFO,
            );
            let report = crate::scheduler::run(&[spec]);
            let task = report.tasks[0].unwrap();
            let expected = expected_address.unwrap_or(task.memory_end - 8);
            assert_eq!(
                task.result,
                Some(crate::task::TaskResult {
                    cause: 7,
                    detail: expected
                })
            );
        }
    }

    #[test_case]
    fn diagnostics_reject_nonwritable_output_pointers() {
        for entry in [
            crate::user::user_diagnostics_sysinfo_bad_pointer as unsafe extern "C" fn(),
            crate::user::user_diagnostics_cap_info_bad_pointer,
            crate::user::user_diagnostics_pmp_info_bad_pointer,
        ] {
            let mut spec = ipc_spec(entry, 1);
            spec.cspace.slots[5] = crate::cap::Capability::new(
                crate::cap::CapObject::SysInfo,
                crate::cap::CapRights::SYSINFO,
            );
            let report = crate::scheduler::run(&[spec]);
            assert_success(report.tasks[0]);
        }
    }

    #[test_case]
    fn diagnostics_require_cspace_authority() {
        let mut spec = ipc_spec(crate::user::user_diagnostics_unauthorized, 1);
        spec.cspace = crate::cap::CSpace::EMPTY;
        let report = crate::scheduler::run(&[spec]);
        assert_success(report.tasks[0]);
    }

    #[test_case]
    fn diagnostics_validate_cross_task_targets() {
        let mut spec = ipc_spec(crate::user::user_diagnostics_target_validation, 1);
        spec.cspace.slots[5] = crate::cap::Capability::new(
            crate::cap::CapObject::SysInfo,
            crate::cap::CapRights::SYSINFO,
        );
        let report = crate::scheduler::run(&[spec]);
        assert_success(report.tasks[0]);
    }

    fn assert_block_and_wake(report: &crate::scheduler::Report) {
        use crate::scheduler::{SwitchReason, TraceEvent};
        assert!(report.trace().contains(&TraceEvent {
            from: 0,
            to: 1,
            reason: SwitchReason::Block,
        }));
        assert!(report.trace().contains(&TraceEvent {
            from: 1,
            to: 0,
            reason: SwitchReason::Wake,
        }));
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
        assert_success(report.tasks[1]);
    }

    #[test_case]
    fn ipc_receiver_blocks_before_sender() {
        let report = crate::scheduler::run(&[
            ipc_spec(crate::user_ipc_tests::ipc_recv_one, 9),
            ipc_spec(crate::user_ipc_tests::ipc_send_zero, 1),
        ]);
        assert_block_and_wake(&report);
    }

    #[test_case]
    fn ipc_sender_blocks_before_receiver() {
        let report = crate::scheduler::run(&[
            ipc_spec(crate::user_ipc_tests::ipc_send_one, 9),
            ipc_spec(crate::user_ipc_tests::ipc_recv_zero, 1),
        ]);
        assert_block_and_wake(&report);
    }

    #[test_case]
    fn ipc_filters_sender_and_receives_any() {
        let report = crate::scheduler::run(&[
            ipc_spec(crate::user_ipc_tests::ipc_filter_receiver, 9),
            ipc_spec(crate::user_ipc_tests::ipc_send_zero, 5),
            ipc_spec(crate::user_ipc_tests::ipc_send_two_marker, 1),
        ]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        for task in report.tasks.into_iter().take(3) {
            assert_success(task);
        }
    }

    #[test_case]
    fn ipc_rejects_invalid_peers() {
        let report =
            crate::scheduler::run(&[ipc_spec(crate::user_ipc_tests::ipc_invalid_calls, 1)]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
    }

    #[test_case]
    fn ipc_wakes_waiters_when_peer_exits() {
        for entry in [
            crate::user_ipc_tests::ipc_send_wait_peer as unsafe extern "C" fn(),
            crate::user_ipc_tests::ipc_recv_wait_peer,
        ] {
            let report =
                crate::scheduler::run(&[ipc_spec(entry, 9), ipc_spec(crate::user::user_demo, 1)]);
            assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
            assert_success(report.tasks[0]);
            assert_success(report.tasks[1]);
        }
    }

    #[test_case]
    fn ipc_rejects_already_terminated_peers() {
        for entry in [
            crate::user_ipc_tests::ipc_send_dead_peer as unsafe extern "C" fn(),
            crate::user_ipc_tests::ipc_recv_dead_peer,
        ] {
            let report =
                crate::scheduler::run(&[ipc_spec(entry, 1), ipc_spec(crate::user::user_demo, 9)]);
            assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
            assert_success(report.tasks[0]);
            assert_success(report.tasks[1]);
        }
    }

    #[test_case]
    fn ipc_reports_all_tasks_blocked() {
        let report = crate::scheduler::run(&[
            ipc_spec(crate::user_ipc_tests::ipc_deadlock_zero, 1),
            ipc_spec(crate::user_ipc_tests::ipc_deadlock_one, 1),
        ]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Deadlocked);
        let first = report.tasks[0].unwrap();
        let second = report.tasks[1].unwrap();
        assert_eq!(first.state, crate::task::TaskState::Blocked);
        assert_eq!(first.waiting, Some(crate::task::Wait::Send { target: 1 }));
        assert_eq!(second.state, crate::task::TaskState::Blocked);
        assert_eq!(second.waiting, Some(crate::task::Wait::Send { target: 0 }));
    }

    #[test_case]
    fn ipc_reports_blocked_receivers() {
        let report = crate::scheduler::run(&[
            ipc_spec(crate::user_ipc_tests::ipc_recv_one, 1),
            ipc_spec(crate::user_ipc_tests::ipc_recv_zero, 1),
        ]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Deadlocked);
        for task in report.tasks.into_iter().take(2) {
            let task = task.unwrap();
            assert_eq!(task.state, crate::task::TaskState::Blocked);
            assert_eq!(
                task.waiting,
                Some(crate::task::Wait::Receive { sender: None })
            );
        }
    }

    #[test_case]
    fn capabilities_reject_missing_handles_and_rights() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};
        let mut spec = ipc_spec(
            crate::user_ipc_tests::cap_reject_invalid_and_missing_rights,
            1,
        );
        spec.cspace = CSpace::EMPTY;
        spec.cspace.slots[1] = Capability::new(CapObject::TaskEndpoint(1), CapRights::RECV);
        spec.cspace.slots[4] = Capability::new(CapObject::Irq(10), CapRights::NONE);
        let report = crate::scheduler::run(&[spec]);
        assert_success(report.tasks[0]);
    }

    #[test_case]
    fn gpio_server_rejects_unauthorized_sender() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};
        let mut sender = ipc_spec(crate::user_gpio::gpio_unauthorized_sender, 9);
        sender.cspace = CSpace::EMPTY;
        sender.cspace.slots[0] = Capability::new(CapObject::TaskEndpoint(1), CapRights::RECV);
        let mut server = ipc_spec(crate::user_gpio::gpio_server_task, 1);
        server.cspace = CSpace::EMPTY;
        server.cspace.slots[1] = Capability::new(
            CapObject::TaskEndpoint(0),
            CapRights::SEND.union(CapRights::RECV),
        );
        let report = crate::scheduler::run(&[sender, server]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
        assert_eq!(report.tasks[1].unwrap().result.unwrap().detail, 0);
    }

    #[test_case]
    fn i2c_server_rejects_unauthorized_sender() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};
        let mut sender = ipc_spec(crate::user_i2c::i2c_unauthorized_sender, 9);
        sender.cspace = CSpace::EMPTY;
        sender.cspace.slots[0] = Capability::new(CapObject::TaskEndpoint(1), CapRights::SEND);
        let mut server = ipc_spec(crate::user_i2c::i2c_server_task, 1);
        server.cspace = CSpace::EMPTY;
        let report = crate::scheduler::run(&[sender, server]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
        assert_success(report.tasks[1]);
    }

    #[test_case]
    fn i2c_server_reports_errors_and_continues() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};
        let mut client = ipc_spec(crate::user_i2c::i2c_error_test_client, 9);
        client.cspace = CSpace::EMPTY;
        client.cspace.slots[0] = Capability::new(
            CapObject::TaskEndpoint(1),
            CapRights::SEND.union(CapRights::RECV),
        );
        let mut server = ipc_spec(crate::user_i2c::i2c_server_task, 1);
        server.cspace = CSpace::EMPTY;
        server.cspace.slots[1] = Capability::new(
            CapObject::TaskEndpoint(0),
            CapRights::SEND.union(CapRights::RECV),
        );
        let report = crate::scheduler::run(&[client, server]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
        assert_success(report.tasks[1]);
    }

    #[test_case]
    fn user_gpio_mmio_is_denied_without_grant() {
        let report = crate::scheduler::run(&[ipc_spec(crate::user_gpio::gpio_mmio_write_probe, 1)]);
        assert_eq!(
            report.tasks[0].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 7,
                detail: crate::task::MmioRegion::GPIO.start + 0x18
            })
        );
    }

    #[test_case]
    fn receive_any_excludes_unauthorized_senders() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};
        let mut receiver = ipc_spec(crate::user_ipc_tests::cap_receive_authorized_any, 1);
        receiver.cspace = CSpace::EMPTY;
        receiver.cspace.slots[2] = Capability::new(CapObject::TaskEndpoint(2), CapRights::RECV);
        let sender = |entry, priority| {
            let mut spec = ipc_spec(entry, priority);
            spec.cspace = CSpace::EMPTY;
            spec.cspace.slots[0] = Capability::new(CapObject::TaskEndpoint(0), CapRights::SEND);
            spec
        };
        let report = crate::scheduler::run(&[
            receiver,
            sender(crate::user_ipc_tests::cap_unauthorized_sender, 9),
            sender(crate::user_ipc_tests::ipc_send_zero, 5),
        ]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        for task in report.tasks.into_iter().take(3) {
            assert_success(task);
        }
    }

    #[test_case]
    fn ipc_uses_local_handles_not_task_ids() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};
        let mut receiver = ipc_spec(crate::user_ipc_tests::cap_remapped_receiver, 9);
        receiver.cspace = CSpace::EMPTY;
        receiver.cspace.slots[7] = Capability::new(CapObject::TaskEndpoint(1), CapRights::RECV);
        let mut sender = ipc_spec(crate::user_ipc_tests::cap_remapped_sender, 1);
        sender.cspace = CSpace::EMPTY;
        sender.cspace.slots[6] = Capability::new(CapObject::TaskEndpoint(0), CapRights::SEND);
        let report = crate::scheduler::run(&[receiver, sender]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
        assert_success(report.tasks[1]);
    }

    #[test_case]
    fn capability_grant_attenuates_and_delivers_authority() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};
        let mut sender = ipc_spec(crate::user_ipc_tests::cap_grant_sender, 1);
        sender.cspace = CSpace::EMPTY;
        sender.cspace.slots[1] = Capability::new(CapObject::TaskEndpoint(1), CapRights::SEND);
        sender.cspace.slots[2] = Capability::new(
            CapObject::TaskEndpoint(2),
            CapRights::SEND.union(CapRights::GRANT),
        );
        let mut recipient = ipc_spec(crate::user_ipc_tests::cap_grant_recipient, 5);
        recipient.cspace = CSpace::EMPTY;
        recipient.cspace.slots[0] = Capability::new(
            CapObject::TaskEndpoint(0),
            CapRights::SEND.union(CapRights::RECV),
        );
        let mut receiver = ipc_spec(crate::user_ipc_tests::cap_grant_receiver, 9);
        receiver.cspace = CSpace::EMPTY;
        receiver.cspace.slots[1] = Capability::new(CapObject::TaskEndpoint(1), CapRights::RECV);
        let report = crate::scheduler::run(&[sender, recipient, receiver]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        for task in report.tasks.into_iter().take(3) {
            assert_success(task);
        }
        assert_eq!(
            report.tasks[1].unwrap().cspace.slots[1],
            Capability::new(CapObject::TaskEndpoint(2), CapRights::SEND)
        );
    }

    fn uart_specs(client: unsafe extern "C" fn()) -> [crate::task::TaskSpec; 2] {
        let mut server = ipc_spec(crate::user_uart::uart_server_task, 9);
        server.mmio = Some(crate::task::MmioRegion::UART);
        server.owned_irq = Some(crate::plic::UART_IRQ);
        [server, ipc_spec(client, 1)]
    }

    #[test_case]
    fn uart_server_writes_from_user_mode() {
        let report = crate::scheduler::run(&uart_specs(crate::user_uart::client_task));
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        let server = report.tasks[0].unwrap();
        assert_eq!(server.state, crate::task::TaskState::Terminated);
        assert_eq!(
            server.result,
            Some(crate::task::TaskResult {
                cause: 0,
                detail: crate::user_uart::MESSAGE.len()
            })
        );
        assert_success(report.tasks[1]);
    }

    #[test_case]
    fn uart_client_cannot_access_server_mmio() {
        let specs = uart_specs(crate::user_uart::client_uart_probe);
        let report = crate::scheduler::run(&[
            specs[0],
            ipc_spec(crate::user_uart::client_uart_probe, 5),
            ipc_spec(crate::user_uart::uart_probe_supervisor_test, 1),
        ]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_eq!(
            report.tasks[0].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 0,
                detail: 1
            })
        );
        assert_eq!(
            report.tasks[1].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 5,
                detail: crate::task::MmioRegion::UART.start
            })
        );
        assert_success(report.tasks[2]);
    }

    #[test_case]
    fn uart_client_cannot_write_server_mmio() {
        let specs = uart_specs(crate::user_uart::client_uart_write_probe);
        let report = crate::scheduler::run(&[
            specs[0],
            ipc_spec(crate::user_uart::client_uart_write_probe, 5),
            ipc_spec(crate::user_uart::uart_probe_supervisor_test, 1),
        ]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_eq!(
            report.tasks[0].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 0,
                detail: 1
            })
        );
        assert_success(report.tasks[2]);
        assert_eq!(
            report.tasks[1].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 7,
                detail: crate::task::MmioRegion::UART.start
            })
        );
    }

    #[test_case]
    fn uart_direct_kernel_syscall_is_retired() {
        let report =
            crate::scheduler::run(&[ipc_spec(crate::user_uart::user_retired_write_syscall, 1)]);
        assert_eq!(
            report.tasks[0].unwrap().result,
            Some(crate::task::TaskResult {
                cause: usize::MAX,
                detail: 1
            })
        );
    }

    #[test_case]
    fn uart_mmio_is_not_executable() {
        let mut spec = ipc_spec(crate::user_uart::user_execute_uart, 1);
        spec.mmio = Some(crate::task::MmioRegion::UART);
        let report = crate::scheduler::run(&[spec]);
        assert_eq!(
            report.tasks[0].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 1,
                detail: crate::task::MmioRegion::UART.start
            })
        );
    }

    #[test_case]
    fn uart_irq_notifies_owner_and_rejects_nonowner() {
        let mut driver = ipc_spec(crate::user_uart::uart_irq_driver_test, 9);
        driver.mmio = Some(crate::task::MmioRegion::UART);
        driver.owned_irq = Some(crate::plic::UART_IRQ);
        crate::timer::inject_uart_on_next_tick(b'R');
        let report = crate::scheduler::run(&[
            driver,
            ipc_spec(crate::user_uart::uart_irq_nonowner_test, 1),
        ]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
        assert_success(report.tasks[1]);
        assert_eq!(report.tasks[0].unwrap().pending_notifications, 0);
        assert!(!report.tasks[0].unwrap().irq_in_flight);
        assert_eq!(report.tasks[0].unwrap().irq_claim_count, 2);
        assert!(report.trace().iter().any(|event| {
            event.from == 0
                && event.to == 1
                && event.reason == crate::scheduler::SwitchReason::Block
        }));
    }

    #[test_case]
    fn uart_irq_preempts_lower_priority_user_task() {
        let mut driver = ipc_spec(crate::user_uart::uart_irq_driver_test, 9);
        driver.mmio = Some(crate::task::MmioRegion::UART);
        driver.owned_irq = Some(crate::plic::UART_IRQ);
        crate::timer::inject_uart_on_next_tick(b'R');
        let report = crate::scheduler::run(&[
            driver,
            ipc_spec(crate::user_uart::uart_irq_nonowner_busy_test, 1),
        ]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
        assert_success(report.tasks[1]);
        assert_eq!(report.tasks[0].unwrap().irq_claim_count, 2);
        assert!(
            report.trace().contains(&crate::scheduler::TraceEvent {
                from: 1,
                to: 0,
                reason: crate::scheduler::SwitchReason::Wake,
            }),
            "trace: {:?}",
            report.trace()
        );
    }

    #[test_case]
    fn combined_receive_wakes_for_irq_despite_sender_filter() {
        let mut driver = ipc_spec(crate::user_uart::uart_filtered_irq_test, 9);
        driver.mmio = Some(crate::task::MmioRegion::UART);
        driver.owned_irq = Some(crate::plic::UART_IRQ);
        crate::timer::inject_uart_when_reader_waits(b'R');
        let report = crate::scheduler::run(&[
            driver,
            ipc_spec(crate::user_ipc_tests::ipc_send_zero, 5),
            ipc_spec(crate::user_uart::uart_irq_nonowner_test, 1),
        ]);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        for task in report.tasks.into_iter().take(3) {
            assert_success(task);
        }
        assert!(report.trace().contains(&crate::scheduler::TraceEvent {
            from: 1,
            to: 2,
            reason: crate::scheduler::SwitchReason::Block,
        }));
    }

    fn set_uart_loopback(enabled: bool) {
        // SAFETY: QEMU virt maps MCR as a byte-wide UART register. Tests call
        // this in M-mode before starting or after returning from the scheduler.
        unsafe {
            core::ptr::write_volatile(
                (crate::task::MmioRegion::UART.start + 4) as *mut u8,
                if enabled { 16 } else { 0 },
            )
        };
    }

    #[test_case]
    fn uart_server_handles_rx_while_waiting_for_ipc() {
        set_uart_loopback(true);
        crate::timer::inject_uart_when_reader_waits(b'R');
        let report =
            crate::scheduler::run(&uart_specs(crate::user_uart::uart_rx_server_client_test));
        set_uart_loopback(false);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_success(report.tasks[0]);
        assert_success(report.tasks[1]);
        assert!(!report.tasks[0].unwrap().irq_in_flight);
        assert_eq!(report.tasks[0].unwrap().irq_claim_count, 1);
        assert!(report.trace().contains(&crate::scheduler::TraceEvent {
            from: 0,
            to: 1,
            reason: crate::scheduler::SwitchReason::Block,
        }));
    }

    #[test_case]
    fn uart_server_buffers_rx_fifo_and_wraps() {
        set_uart_loopback(true);
        let report = crate::scheduler::run(&uart_specs(crate::user_uart::uart_ring_client_test));
        set_uart_loopback(false);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_eq!(
            report.tasks[0].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 0,
                detail: 96,
            })
        );
        assert_success(report.tasks[1]);
        assert_eq!(report.tasks[0].unwrap().irq_claim_count, 96);
    }

    #[test_case]
    fn uart_server_accepts_packed_tx_and_rejects_bad_lengths() {
        let report = crate::scheduler::run(&uart_specs(crate::user_uart::uart_packed_client_test));
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_eq!(
            report.tasks[0].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 0,
                detail: core::mem::size_of::<usize>(),
            })
        );
        assert_success(report.tasks[1]);
    }

    #[test_case]
    fn uart_server_reports_overflow_and_preserves_buffered_bytes() {
        set_uart_loopback(true);
        let report =
            crate::scheduler::run(&uart_specs(crate::user_uart::uart_overflow_client_test));
        set_uart_loopback(false);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_eq!(
            report.tasks[0].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 0,
                detail: 65,
            })
        );
        assert_success(report.tasks[1]);
    }

    #[test_case]
    fn uart_server_services_tx_with_a_pending_reader() {
        set_uart_loopback(true);
        let specs = uart_specs(crate::user_uart::uart_interleaved_reader_test);
        let report = crate::scheduler::run(&[
            specs[0],
            ipc_spec(crate::user_uart::uart_interleaved_stop_reader_test, 5),
            ipc_spec(crate::user_uart::uart_interleaved_writer_test, 1),
        ]);
        set_uart_loopback(false);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_eq!(
            report.tasks[0].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 0,
                detail: 1,
            })
        );
        assert_success(report.tasks[1]);
        assert_success(report.tasks[2]);
        assert_eq!(report.tasks[0].unwrap().irq_claim_count, 1);
    }

    #[test_case]
    fn uart_server_serves_waiting_readers_in_arrival_order() {
        set_uart_loopback(true);
        let specs = uart_specs(crate::user_uart::uart_second_reader_test);
        let report = crate::scheduler::run(&[
            specs[0],
            ipc_spec(crate::user_uart::uart_second_reader_test, 5),
            ipc_spec(crate::user_uart::uart_interleaved_reader_test, 6),
            ipc_spec(crate::user_uart::uart_two_bytes_writer_test, 1),
        ]);
        set_uart_loopback(false);
        assert_eq!(report.status, crate::scheduler::RunStatus::Completed);
        assert_eq!(
            report.tasks[0].unwrap().result,
            Some(crate::task::TaskResult {
                cause: 0,
                detail: 2,
            })
        );
        for task in report.tasks.into_iter().skip(1).take(3) {
            assert_success(task);
        }
    }
}
