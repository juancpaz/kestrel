use crate::platform::{Platform, PlatformHal};
#[cfg(not(kani))]
use core::ptr::{addr_of, write_bytes};

pub const MAX_TASKS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum TaskState {
    Ready,
    Running,
    Blocked,
    Terminated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Wait {
    Send { target: usize },
    Receive { sender: Option<usize> },
    ReceiveTimeout { sender: Option<usize> },
    ReceiveOrNotify { sender: Option<usize> },
    Notify,
    Sleep,
    Budget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MmioRegion {
    pub start: usize,
    pub size: usize,
}

impl MmioRegion {
    pub const UART: Self = Self {
        start: Platform::UART_BASE,
        size: Platform::UART_SIZE,
    };

    pub const GPIO: Self = Self {
        start: 0xd000_0000,
        size: 32,
    };
    pub const I2C: Self = Self {
        start: 0x4009_0000,
        size: 4096,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Context {
    pub registers: [usize; 32],
    pub mepc: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct TaskResult {
    pub cause: usize,
    pub detail: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct TaskSnapshot {
    pub id: u64,
    pub state: u64,
    pub priority: u64,
    pub ticks_used: u64,
    pub wake_deadline_ticks: u64,
    pub pmp_region_count: u64,
    pub hart_id: u64,
    pub run_ticks: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Task {
    pub id: usize,
    pub state: TaskState,
    pub running_hart: Option<usize>,
    pub priority: u8,
    pub context: Context,
    pub memory_start: usize,
    pub memory_end: usize,
    pub mmio: Option<MmioRegion>,
    pub waiting: Option<Wait>,
    pub wake_deadline_ticks: Option<u64>,
    pub cpu_budget_ticks: Option<u32>,
    pub cspace: crate::cap::CSpace,
    pub ticks_used_in_quantum: u32,
    pub ticks_used: u64,
    pub run_ticks: u64,
    pub pending_notifications: u64,
    pub owned_irq: Option<u32>,
    pub irq_in_flight: bool,
    #[cfg(test)]
    pub irq_claim_count: usize,
    pub result: Option<TaskResult>,
}

#[derive(Clone, Copy)]
pub struct TaskSpec {
    pub entry: usize,
    pub priority: u8,
    pub mmio: Option<MmioRegion>,
    pub owned_irq: Option<u32>,
    pub cpu_budget_ticks: Option<u32>,
    pub cspace: crate::cap::CSpace,
}

#[cfg(not(kani))]
extern "C" {
    static _user_start: u8;
    static _user_code_end: u8;
}

impl Task {
    pub(crate) fn new(id: usize, spec: TaskSpec) -> Self {
        #[cfg(not(kani))]
        {
            let code_start = addr_of!(_user_start) as usize;
            let code_end = addr_of!(_user_code_end) as usize;
            assert!(
                spec.entry >= code_start && spec.entry < code_end && spec.entry.is_multiple_of(2)
            );
        }
        #[cfg(not(kani))]
        let (memory_start, memory_end) = crate::pmp::task_range(id);
        #[cfg(kani)]
        let (memory_start, memory_end) = (0, 0);
        #[cfg(not(kani))]
        assert!(memory_start.is_multiple_of(4096) && memory_end.is_multiple_of(16));
        #[cfg(not(kani))]
        // SAFETY: task_range validates the linker-reserved private slot. Task
        // creation runs before U-mode starts, so no task can access it concurrently.
        unsafe {
            write_bytes(memory_start as *mut u8, 0, memory_end - memory_start)
        };
        let mut context = Context {
            registers: [0; 32],
            mepc: spec.entry,
        };
        context.registers[2] = memory_end;
        Self {
            id,
            state: TaskState::Ready,
            running_hart: None,
            priority: spec.priority,
            context,
            memory_start,
            memory_end,
            mmio: spec.mmio,
            waiting: None,
            wake_deadline_ticks: None,
            cpu_budget_ticks: spec.cpu_budget_ticks,
            cspace: spec.cspace,
            ticks_used_in_quantum: 0,
            ticks_used: 0,
            run_ticks: 0,
            pending_notifications: 0,
            owned_irq: spec.owned_irq,
            irq_in_flight: false,
            #[cfg(test)]
            irq_claim_count: 0,
            result: None,
        }
    }
}
