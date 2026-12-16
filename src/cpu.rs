use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub const MAX_HARTS: usize = 2;
const NO_TASK: usize = usize::MAX;

struct TickCounter {
    low: AtomicUsize,
    #[cfg(target_pointer_width = "32")]
    high: AtomicUsize,
}

impl TickCounter {
    const fn new() -> Self {
        Self {
            low: AtomicUsize::new(0),
            #[cfg(target_pointer_width = "32")]
            high: AtomicUsize::new(0),
        }
    }

    fn reset(&self) {
        self.low.store(0, Ordering::Relaxed);
        #[cfg(target_pointer_width = "32")]
        self.high.store(0, Ordering::Relaxed);
    }

    fn increment(&self) {
        #[cfg(target_pointer_width = "64")]
        {
            let _ = self
                .low
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                    Some(value.saturating_add(1))
                });
        }
        #[cfg(target_pointer_width = "32")]
        {
            let low = self.low.load(Ordering::Relaxed);
            let high = self.high.load(Ordering::Relaxed);
            if low == usize::MAX {
                if high == usize::MAX {
                    return;
                }
                self.low.store(0, Ordering::Relaxed);
                self.high.store(high + 1, Ordering::Relaxed);
            } else {
                self.low.store(low + 1, Ordering::Relaxed);
            }
        }
    }

    fn get(&self) -> u64 {
        #[cfg(target_pointer_width = "64")]
        {
            self.low.load(Ordering::Relaxed) as u64
        }
        #[cfg(target_pointer_width = "32")]
        {
            ((self.high.load(Ordering::Relaxed) as u64) << 32)
                | self.low.load(Ordering::Relaxed) as u64
        }
    }
}

pub struct PerCpu {
    current_task: AtomicUsize,
    last_task: AtomicUsize,
    exception_stack_top: AtomicUsize,
    ticks: TickCounter,
    idle_ticks: TickCounter,
    preemptions: AtomicUsize,
    active: AtomicBool,
    first_task_started: AtomicBool,
}

impl PerCpu {
    const fn new() -> Self {
        Self {
            current_task: AtomicUsize::new(NO_TASK),
            last_task: AtomicUsize::new(NO_TASK),
            exception_stack_top: AtomicUsize::new(0),
            ticks: TickCounter::new(),
            idle_ticks: TickCounter::new(),
            preemptions: AtomicUsize::new(0),
            active: AtomicBool::new(false),
            first_task_started: AtomicBool::new(false),
        }
    }
}

static PER_CPU: [PerCpu; MAX_HARTS] = [PerCpu::new(), PerCpu::new()];

fn cpu(hart: usize) -> &'static PerCpu {
    assert!(hart < MAX_HARTS, "unsupported hart ID");
    &PER_CPU[hart]
}

pub fn init(hart: usize, exception_stack_top: usize) {
    assert!(exception_stack_top.is_multiple_of(16));
    let cpu = cpu(hart);
    cpu.current_task.store(NO_TASK, Ordering::Relaxed);
    cpu.last_task.store(NO_TASK, Ordering::Relaxed);
    cpu.exception_stack_top
        .store(exception_stack_top, Ordering::Release);
    cpu.ticks.reset();
    cpu.idle_ticks.reset();
    cpu.preemptions.store(0, Ordering::Relaxed);
    cpu.active.store(false, Ordering::Relaxed);
    cpu.first_task_started.store(false, Ordering::Relaxed);
}

pub fn mark_active(hart: usize) {
    cpu(hart).active.store(true, Ordering::Release);
}

pub fn active_harts() -> usize {
    PER_CPU
        .iter()
        .filter(|cpu| cpu.active.load(Ordering::Acquire))
        .count()
}

pub fn exception_stack_top(hart: usize) -> usize {
    cpu(hart).exception_stack_top.load(Ordering::Acquire)
}

pub fn current_task(hart: usize) -> Option<usize> {
    match cpu(hart).current_task.load(Ordering::Acquire) {
        NO_TASK => None,
        task => Some(task),
    }
}

pub fn set_current_task(hart: usize, task: Option<usize>) {
    cpu(hart)
        .current_task
        .store(task.unwrap_or(NO_TASK), Ordering::Release);
}

pub fn last_task(hart: usize) -> Option<usize> {
    match cpu(hart).last_task.load(Ordering::Acquire) {
        NO_TASK => None,
        task => Some(task),
    }
}

pub fn set_last_task(hart: usize, task: usize) {
    cpu(hart).last_task.store(task, Ordering::Release);
}

pub fn record_tick(hart: usize) {
    cpu(hart).ticks.increment();
}

pub fn record_idle_tick(hart: usize) {
    cpu(hart).idle_ticks.increment();
}

pub fn tick_counters(hart: usize) -> (u64, u64) {
    let cpu = cpu(hart);
    (cpu.ticks.get(), cpu.idle_ticks.get())
}

pub fn record_preemption(hart: usize) {
    cpu(hart).preemptions.fetch_add(1, Ordering::Relaxed);
}

pub fn mark_first_task_started(hart: usize) -> bool {
    !cpu(hart).first_task_started.swap(true, Ordering::AcqRel)
}

#[cfg(not(test))]
pub fn has_started_task(hart: usize) -> bool {
    cpu(hart).first_task_started.load(Ordering::Acquire)
}

pub fn hart_id() -> usize {
    #[cfg(kani)]
    {
        0
    }
    #[cfg(not(kani))]
    {
        let hart: usize;
        // SAFETY: mhartid is a read-only machine CSR available to the kernel
        // while executing in M-mode on the current hart.
        unsafe { core::arch::asm!("csrr {}, mhartid", out(reg) hart) };
        hart
    }
}
