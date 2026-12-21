#[cfg(not(kani))]
use core::arch::asm;
use core::sync::atomic::{AtomicBool, Ordering};

use crate::cpu::{self, MAX_HARTS};
use crate::platform::PlatformHal;
use crate::sync::{KernelLock, SpinLockGuard};
use crate::task::{Task, TaskResult, TaskSpec, TaskState, Wait, MAX_TASKS};
use crate::trap::TrapFrame;

#[cfg(test)]
const TRACE_CAPACITY: usize = 1024;

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraceEvent {
    pub from: u8,
    pub to: u8,
    pub reason: SwitchReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SwitchReason {
    Timer,
    Yield,
    Exit,
    Block,
    Wake,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStatus {
    Completed,
    Deadlocked,
}

#[derive(Clone, Copy)]
struct Scheduler {
    tasks: [Option<Task>; MAX_TASKS],
    status: Option<RunStatus>,
    quantum_deadline_ticks: [u64; MAX_HARTS],
    #[cfg(test)]
    trace: [TraceEvent; TRACE_CAPACITY],
    #[cfg(test)]
    trace_len: usize,
}

fn sleep_deadline(now_ticks: u64, milliseconds: usize, frequency_hz: u64) -> Option<u64> {
    if milliseconds == 0 || frequency_hz == 0 {
        return None;
    }
    let milliseconds = u64::try_from(milliseconds).ok()?;
    let scaled_ticks = frequency_hz.checked_mul(milliseconds)?;
    let whole_ticks = scaled_ticks / 1000;
    let rounded_ticks = whole_ticks.checked_add(u64::from(scaled_ticks % 1000 != 0))?;
    now_ticks.checked_add(rounded_ticks)
}

impl Scheduler {
    const fn new() -> Self {
        Self {
            tasks: [None; MAX_TASKS],
            status: None,
            quantum_deadline_ticks: [0; MAX_HARTS],
            #[cfg(test)]
            trace: [TraceEvent {
                from: 0,
                to: 0,
                reason: SwitchReason::Timer,
            }; TRACE_CAPACITY],
            #[cfg(test)]
            trace_len: 0,
        }
    }

    fn next_ready(&self, after: usize, hart: usize) -> Option<usize> {
        // Larger priorities win; the scan order rotates equal priorities.
        let mut selected: Option<usize> = None;
        for offset in 1..=MAX_TASKS {
            let index = (after + offset) % MAX_TASKS;
            if let Some(task) = self.tasks[index].as_ref() {
                if task.state == TaskState::Ready
                    && task.running_hart.is_none()
                    && (task.owned_irq.is_none() || hart == 0)
                    && selected
                        .map(|best| task.priority > self.tasks[best].unwrap().priority)
                        .unwrap_or(true)
                {
                    selected = Some(index);
                }
            }
        }
        selected
    }

    fn assign_running(&mut self, index: usize, hart: usize) -> bool {
        let Some(task) = self.tasks[index].as_mut() else {
            return false;
        };
        if task.state != TaskState::Ready || task.running_hart.is_some() {
            return false;
        }
        task.state = TaskState::Running;
        task.running_hart = Some(hart);
        true
    }

    fn wake_expired(&mut self, now_ticks: u64) -> Option<usize> {
        let mut highest_woken: Option<(usize, u8)> = None;
        for id in 0..MAX_TASKS {
            let Some(task) = self.tasks[id].as_mut() else {
                continue;
            };
            if task.state != TaskState::Blocked
                || !task
                    .wake_deadline_ticks
                    .is_some_and(|deadline| deadline <= now_ticks)
            {
                continue;
            }
            match task.waiting {
                Some(Wait::ReceiveTimeout { .. } | Wait::Send { .. }) => {
                    task.context.registers[10] = crate::ipc::TIMED_OUT;
                }
                Some(Wait::Sleep | Wait::Budget) => {}
                _ => panic!("timer deadline belongs to a non-timed wait"),
            }
            task.state = TaskState::Ready;
            task.waiting = None;
            task.wake_deadline_ticks = None;
            task.ticks_used_in_quantum = 0;
            let priority = task.priority;
            if highest_woken
                .map(|(_, best_priority)| priority > best_priority)
                .unwrap_or(true)
            {
                highest_woken = Some((id, priority));
            }
        }
        highest_woken.map(|(id, _)| id)
    }

    fn has_future_timer_wait(&self, now_ticks: u64) -> bool {
        self.tasks.iter().flatten().any(|task| {
            task.state == TaskState::Blocked
                && task
                    .wake_deadline_ticks
                    .is_some_and(|deadline| deadline > now_ticks)
        })
    }

    fn program_next_timer(&self, hart: usize, now_ticks: u64) {
        let next_deadline = self
            .tasks
            .iter()
            .flatten()
            .filter(|task| task.state == TaskState::Blocked)
            .filter_map(|task| task.wake_deadline_ticks)
            .filter(|deadline| *deadline > now_ticks)
            .fold(self.quantum_deadline_ticks[hart], u64::min);
        crate::timer::program_deadline(hart, next_deadline);
    }

    fn advance_timer(&mut self, hart: usize, now_ticks: u64) -> (bool, Option<usize>) {
        let quantum_due = now_ticks >= self.quantum_deadline_ticks[hart];
        let woken = self.wake_expired(now_ticks);
        if quantum_due {
            self.quantum_deadline_ticks[hart] =
                now_ticks.saturating_add(crate::timer::scheduler_quantum_ticks());
        }
        self.program_next_timer(hart, now_ticks);
        (quantum_due, woken)
    }

    fn record_quantum(&mut self, hart: usize, running_task: Option<usize>) {
        cpu::record_tick(hart);
        if let Some(task_id) = running_task {
            let task = self.tasks[task_id]
                .as_mut()
                .expect("quantum belongs to an active task");
            assert_eq!(task.state, TaskState::Running);
            assert_eq!(task.running_hart, Some(hart));
            task.run_ticks = task.run_ticks.saturating_add(1);
        } else {
            cpu::record_idle_tick(hart);
        }
    }

    fn save_current(
        &mut self,
        hart: usize,
        frame: &TrapFrame,
        mepc: usize,
        state: TaskState,
        wait: Option<Wait>,
    ) {
        let current = cpu::current_task(hart).expect("no running task on current hart");
        let task = self.tasks[current].as_mut().expect("missing running task");
        assert_eq!(task.state, TaskState::Running);
        assert_eq!(task.running_hart, Some(hart));
        task.context.registers = frame.registers;
        task.context.mepc = mepc;
        task.state = state;
        if state != TaskState::Running {
            task.running_hart = None;
        }
        task.waiting = wait;
        if state != TaskState::Blocked {
            task.wake_deadline_ticks = None;
        }
    }

    fn switch(
        &mut self,
        hart: usize,
        frame: &mut TrapFrame,
        current: usize,
        _reason: SwitchReason,
    ) {
        self.advance_timer(hart, crate::timer::time());
        while self.next_ready(current, hart).is_none() {
            let now_ticks = crate::timer::time();
            self.wake_expired(now_ticks);
            self.program_next_timer(hart, now_ticks);
            if self.next_ready(current, hart).is_some() {
                break;
            }
            if SMP_RUNNING.load(Ordering::Acquire) {
                cpu::set_current_task(hart, None);
                crate::trap::finish_user_task(frame, 0, 0);
                return;
            }
            let waiting_for_irq = self.tasks.iter().flatten().any(|task| {
                task.state == TaskState::Blocked
                    && matches!(
                        task.waiting,
                        Some(Wait::Notify | Wait::ReceiveOrNotify { .. })
                    )
                    && task.owned_irq.is_some()
            });
            if !waiting_for_irq && !self.has_future_timer_wait(now_ticks) {
                break;
            }
            #[cfg(test)]
            for server in self.tasks.iter().flatten() {
                if server.state == TaskState::Blocked
                    && matches!(server.waiting, Some(Wait::ReceiveOrNotify { .. }))
                    && self.tasks.iter().flatten().any(|client| {
                        client.state == TaskState::Blocked
                            && client.waiting
                                == Some(Wait::Receive {
                                    sender: Some(server.id),
                                })
                    })
                {
                    crate::timer::allow_uart_injection();
                }
            }
            #[cfg(not(kani))]
            let pending: usize;
            #[cfg(not(kani))]
            // SAFETY: The kernel is in M-mode on the current hart. WFI waits
            // for a locally enabled interrupt and mip is an M-mode CSR.
            unsafe {
                asm!("wfi");
                asm!("csrr {}, mip", out(reg) pending);
            }
            #[cfg(kani)]
            let pending = 0;
            if pending & (1 << 11) != 0 {
                self.claim_external();
            }
            if pending & (1 << 7) != 0 {
                crate::timer::handle_interrupt();
                self.advance_timer(hart, crate::timer::time());
            }
        }
        if let Some(next) = self.next_ready(current, hart) {
            #[cfg(test)]
            if next != current {
                assert!(self.trace_len < TRACE_CAPACITY, "scheduler trace is full");
                self.trace[self.trace_len] = TraceEvent {
                    from: current as u8,
                    to: next as u8,
                    reason: _reason,
                };
                self.trace_len += 1;
            }
            assert!(self.assign_running(next, hart));
            let task = self.tasks[next].as_mut().expect("missing ready task");
            cpu::set_current_task(hart, Some(next));
            crate::pmp::activate(task.id, task.mmio);
            frame.registers = task.context.registers;
            #[cfg(not(kani))]
            // SAFETY: The selected context was saved from, or initialized for,
            // a validated user entry; M-mode owns mepc until mret.
            unsafe {
                asm!("csrw mepc, {}", in(reg) task.context.mepc)
            };
        } else {
            self.status = Some(
                if self
                    .tasks
                    .iter()
                    .flatten()
                    .any(|task| task.state == TaskState::Blocked)
                {
                    RunStatus::Deadlocked
                } else {
                    RunStatus::Completed
                },
            );
            cpu::set_current_task(hart, None);
            crate::trap::finish_user_task(frame, 0, 0);
        }
    }

    fn claim_external(&mut self) -> Option<usize> {
        let irq = crate::plic::claim()?;
        let task = self
            .tasks
            .iter_mut()
            .flatten()
            .find(|task| task.owned_irq == Some(irq) && task.state != TaskState::Terminated)
            .expect("claimed IRQ without a live owner");
        assert!(!task.irq_in_flight, "IRQ already in flight");
        task.irq_in_flight = true;
        #[cfg(test)]
        {
            task.irq_claim_count += 1;
        }
        task.pending_notifications |= 1u64 << irq;
        if task.state == TaskState::Blocked {
            match task.waiting {
                Some(Wait::Notify) => {
                    crate::ipc::write_notification(
                        &mut task.context.registers,
                        10,
                        task.pending_notifications,
                    );
                }
                Some(Wait::ReceiveOrNotify { .. }) => {
                    task.context.registers[10] = crate::ipc::NOTIFICATION;
                    crate::ipc::write_notification(
                        &mut task.context.registers,
                        11,
                        task.pending_notifications,
                    );
                }
                _ => return None,
            }
            task.pending_notifications = 0;
            task.waiting = None;
            task.wake_deadline_ticks = None;
            task.ticks_used_in_quantum = 0;
            task.state = TaskState::Ready;
            Some(task.id)
        } else {
            None
        }
    }
}

static STATE: KernelLock<Scheduler> = KernelLock::new(Scheduler::new());
static ACTIVE: AtomicBool = AtomicBool::new(false);
static SMP_RUNNING: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
pub struct Report {
    pub tasks: [Option<Task>; MAX_TASKS],
    pub status: RunStatus,
    #[cfg(test)]
    trace: [TraceEvent; TRACE_CAPACITY],
    #[cfg(test)]
    trace_len: usize,
}

#[cfg(test)]
impl Report {
    pub fn trace(&self) -> &[TraceEvent] {
        &self.trace[..self.trace_len]
    }
}

struct InterruptGuard {
    was_enabled: bool,
}

impl InterruptGuard {
    fn new() -> Self {
        #[cfg(not(kani))]
        {
            let status: usize;
            // SAFETY: The current hart accesses mstatus in M-mode and
            // disables local machine interrupts before acquiring KernelLock.
            unsafe { asm!("csrrci {}, mstatus, 8", out(reg) status) };
            Self {
                was_enabled: status & 8 != 0,
            }
        }
        #[cfg(kani)]
        {
            Self { was_enabled: false }
        }
    }
}

impl Drop for InterruptGuard {
    fn drop(&mut self) {
        if self.was_enabled {
            #[cfg(not(kani))]
            // SAFETY: This restores this hart's saved M-mode interrupt bit
            // after its KernelLock guard has gone out of scope.
            unsafe {
                asm!("csrsi mstatus, 8")
            };
        }
    }
}

fn with_state<R>(f: impl FnOnce(&mut Scheduler) -> R) -> R {
    let interrupt_guard = InterruptGuard::new();
    let mut state: SpinLockGuard<'_, Scheduler> = STATE.lock();
    let result = f(&mut state);
    drop(state);
    drop(interrupt_guard);
    result
}

fn current_task(hart: usize) -> usize {
    cpu::current_task(hart).expect("no task running on current hart")
}

fn notify_hart_if_needed(state: &Scheduler, current_hart: usize) {
    if !SMP_RUNNING.load(Ordering::Acquire) {
        return;
    }
    let other_hart = 1 - current_hart;
    let Some(ready) = state.next_ready(MAX_TASKS - 1, other_hart) else {
        return;
    };
    let should_interrupt = match cpu::current_task(other_hart) {
        None => true,
        Some(running) => {
            state.tasks[ready].unwrap().priority > state.tasks[running].unwrap().priority
        }
    };
    if should_interrupt {
        crate::platform::Platform::send_ipi(other_hart);
    }
}

pub fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

fn valid_output_destination(start: usize, end: usize, address: usize, size: usize) -> bool {
    address >= start && address.checked_add(size).is_some_and(|last| last <= end)
}

fn valid_snapshot_destination(start: usize, end: usize, address: usize) -> bool {
    valid_output_destination(
        start,
        end,
        address,
        core::mem::size_of::<crate::task::TaskSnapshot>(),
    )
}

#[cfg(not(kani))]
pub fn task_info(frame: &mut TrapFrame) -> bool {
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        let caller = state.tasks[current].as_ref().expect("missing running task");
        if let Err(error) = caller.cspace.sysinfo(frame.registers[12]) {
            frame.registers[10] = crate::ipc::capability_error(error);
            return true;
        }
        let slot = frame.registers[10];
        if slot >= MAX_TASKS {
            frame.registers[10] = crate::ipc::INVALID;
            return true;
        }
        let Some(task) = state.tasks[slot].as_ref() else {
            frame.registers[10] = crate::ipc::NOT_FOUND;
            return true;
        };
        let address = frame.registers[11];
        if !valid_snapshot_destination(caller.memory_start, caller.memory_end, address) {
            return false;
        }
        let snapshot = crate::task::TaskSnapshot {
            id: task.id as u64,
            state: match task.state {
                TaskState::Ready => 0,
                TaskState::Running => 1,
                TaskState::Blocked => 2,
                TaskState::Terminated => 3,
            },
            priority: u64::from(task.priority),
            ticks_used: task.ticks_used,
            wake_deadline_ticks: task.wake_deadline_ticks.unwrap_or(0),
            pmp_region_count: 2 + u64::from(task.mmio.is_some()),
            hart_id: task.running_hart.map_or(u64::MAX, |owner| owner as u64),
            run_ticks: task.run_ticks,
        };
        // SAFETY: The checked range lies entirely in the current task's
        // linker-reserved RAM, disjoint from kernel state; interrupts are
        // disabled and write_unaligned permits any byte address.
        unsafe { (address as *mut crate::task::TaskSnapshot).write_unaligned(snapshot) };
        frame.registers[10] = crate::ipc::OK;
        frame.registers[11] = hart;
        true
    })
}

#[cfg(not(kani))]
pub fn sysinfo(frame: &mut TrapFrame) {
    use crate::platform::{Platform, PlatformHal, SystemInfo};

    if !active() {
        frame.registers[10] = crate::ipc::UNAVAILABLE;
        return;
    }
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        let caller = state.tasks[current].as_ref().expect("missing running task");
        if !caller.cspace.has_sysinfo() {
            frame.registers[10] = crate::ipc::ERR_PERMISSION_DENIED;
            return;
        }
        let address = frame.registers[10];
        if !valid_output_destination(
            caller.memory_start,
            caller.memory_end,
            address,
            core::mem::size_of::<SystemInfo>(),
        ) {
            frame.registers[10] = crate::ipc::INVALID;
            return;
        }
        let info = SystemInfo {
            architecture: u64::from(usize::BITS),
            platform: Platform::PLATFORM_ID,
            pmp_mode: Platform::PMP_MODE,
            timer_frequency_hz: Platform::timer_freq_hz(),
            max_tasks: MAX_TASKS as u64,
            syscall_abi_version: 5,
            shell_protocol_version: 4,
            active_harts: crate::cpu::active_harts() as u64,
            max_harts: crate::cpu::MAX_HARTS as u64,
            tick_hz: Platform::timer_freq_hz() / crate::timer::scheduler_quantum_ticks(),
            total_ticks: Platform::timer_now_ticks(),
            hart_total_ticks: [
                crate::cpu::tick_counters(0).0,
                crate::cpu::tick_counters(1).0,
            ],
            hart_idle_ticks: [
                crate::cpu::tick_counters(0).1,
                crate::cpu::tick_counters(1).1,
            ],
        };
        // SAFETY: The entire unaligned destination is inside the current
        // task's private writable RAM; the fixed snapshot contains no pointers.
        unsafe { (address as *mut SystemInfo).write_unaligned(info) };
        frame.registers[10] = crate::ipc::OK;
    });
}

#[cfg(not(kani))]
pub fn cap_info(frame: &mut TrapFrame) {
    if !active() {
        frame.registers[10] = crate::ipc::UNAVAILABLE;
        return;
    }
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        let caller = state.tasks[current].as_ref().expect("missing running task");
        if !caller.cspace.has_sysinfo() {
            frame.registers[10] = crate::ipc::ERR_PERMISSION_DENIED;
            return;
        }
        let target_id = frame.registers[10];
        if target_id >= MAX_TASKS {
            frame.registers[10] = crate::ipc::INVALID;
            return;
        }
        let Some(target) = state.tasks[target_id].as_ref() else {
            frame.registers[10] = crate::ipc::NOT_FOUND;
            return;
        };
        let slot = frame.registers[11];
        if slot >= crate::cap::MAX_CAPS_PER_TASK {
            frame.registers[10] = crate::ipc::INVALID;
            return;
        }
        let snapshot = match target.cspace.snapshot(slot) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                frame.registers[10] = crate::ipc::capability_error(error);
                return;
            }
        };
        let address = frame.registers[12];
        if !valid_output_destination(
            caller.memory_start,
            caller.memory_end,
            address,
            core::mem::size_of::<crate::cap::CapSnapshot>(),
        ) {
            frame.registers[10] = crate::ipc::INVALID;
            return;
        }
        // SAFETY: The full unaligned snapshot destination is within the
        // current task's private writable RAM and the snapshot has no pointers.
        unsafe { (address as *mut crate::cap::CapSnapshot).write_unaligned(snapshot) };
        frame.registers[10] = crate::ipc::OK;
    });
}

#[cfg(not(kani))]
pub fn pmp_info(frame: &mut TrapFrame) {
    if !active() {
        frame.registers[10] = crate::ipc::UNAVAILABLE;
        return;
    }
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        let caller = state.tasks[current].as_ref().expect("missing running task");
        if !caller.cspace.has_sysinfo() {
            frame.registers[10] = crate::ipc::ERR_PERMISSION_DENIED;
            return;
        }
        let target_id = frame.registers[10];
        if target_id >= MAX_TASKS {
            frame.registers[10] = crate::ipc::INVALID;
            return;
        }
        let Some(target) = state.tasks[target_id].as_ref() else {
            frame.registers[10] = crate::ipc::NOT_FOUND;
            return;
        };
        let index = frame.registers[11];
        if index >= crate::pmp::MAX_PMP_REGIONS {
            frame.registers[10] = crate::ipc::INVALID;
            return;
        }
        let Some(snapshot) = crate::pmp::region_snapshot(target.id, target.mmio, index) else {
            frame.registers[10] = crate::ipc::NOT_FOUND;
            return;
        };
        let address = frame.registers[12];
        if !valid_output_destination(
            caller.memory_start,
            caller.memory_end,
            address,
            core::mem::size_of::<crate::pmp::PmpRegionSnapshot>(),
        ) {
            frame.registers[10] = crate::ipc::INVALID;
            return;
        }
        // SAFETY: The full unaligned snapshot destination is within the
        // current task's private writable RAM and the snapshot has no pointers.
        unsafe { (address as *mut crate::pmp::PmpRegionSnapshot).write_unaligned(snapshot) };
        frame.registers[10] = crate::ipc::OK;
    });
}

#[cfg(not(kani))]
pub fn bootsel(frame: &mut TrapFrame) {
    use crate::platform::{BootSelectError, Platform, PlatformHal};

    if !active() {
        frame.registers[10] = crate::ipc::UNAVAILABLE;
        return;
    }
    let hart = cpu::hart_id();
    let authorized = with_state(|state| {
        let current = current_task(hart);
        state.tasks[current]
            .as_ref()
            .expect("missing running task")
            .cspace
            .has_any_right(crate::cap::CapRights::REBOOT.union(crate::cap::CapRights::SYSINFO))
    });
    if !authorized {
        frame.registers[10] = crate::ipc::ERR_PERMISSION_DENIED;
        return;
    }
    frame.registers[10] = match Platform::boot_select() {
        Ok(()) => crate::ipc::OK,
        #[cfg(feature = "platform-qemu")]
        Err(BootSelectError::Unsupported) => crate::ipc::ERR_UNSUPPORTED,
        #[cfg(feature = "platform-rp2350")]
        Err(BootSelectError::Failed) => crate::ipc::INVALID,
    };
}

pub fn sleep_ms(frame: &mut TrapFrame, mepc: usize) {
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        let milliseconds = frame.registers[10];
        if milliseconds == 0 {
            frame.registers[10] = crate::ipc::OK;
            state.tasks[current].as_mut().unwrap().ticks_used_in_quantum = 0;
            state.save_current(hart, frame, mepc, TaskState::Ready, None);
            state.switch(hart, frame, current, SwitchReason::Yield);
            return;
        }

        let Some(deadline) = sleep_deadline(
            crate::timer::time(),
            milliseconds,
            crate::timer::timer_freq_hz(),
        ) else {
            frame.registers[10] = crate::ipc::INVALID;
            return;
        };
        frame.registers[10] = crate::ipc::OK;
        state.tasks[current].as_mut().unwrap().ticks_used_in_quantum = 0;
        state.save_current(hart, frame, mepc, TaskState::Blocked, Some(Wait::Sleep));
        state.tasks[current].as_mut().unwrap().wake_deadline_ticks = Some(deadline);
        state.switch(hart, frame, current, SwitchReason::Block);
    });
}

pub fn handle_timer(hart: usize, frame: &mut TrapFrame, mepc: usize) {
    if hart == 0 {
        crate::platform::Platform::watchdog_kick();
    }
    with_state(|state| {
        let current = current_task(hart);
        let (quantum_due, woken) = state.advance_timer(hart, crate::timer::time());
        if woken.is_some() {
            notify_hart_if_needed(state, hart);
        }
        if quantum_due {
            state.record_quantum(hart, Some(current));
            cpu::record_preemption(hart);
            let task = state.tasks[current].as_mut().expect("missing running task");
            assert_eq!(task.state, TaskState::Running);
            task.ticks_used_in_quantum = task.ticks_used_in_quantum.saturating_add(1);
            task.ticks_used = task.ticks_used.saturating_add(1);
            let budget_exhausted = task
                .cpu_budget_ticks
                .is_some_and(|budget| task.ticks_used_in_quantum >= budget);
            if budget_exhausted {
                let wake_deadline = state.quantum_deadline_ticks[hart];
                state.save_current(hart, frame, mepc, TaskState::Blocked, Some(Wait::Budget));
                state.tasks[current].as_mut().unwrap().wake_deadline_ticks = Some(wake_deadline);
            } else {
                state.save_current(hart, frame, mepc, TaskState::Ready, None);
            }
            state.switch(hart, frame, current, SwitchReason::Timer);
        } else if woken.is_some_and(|id| {
            state.tasks[id].unwrap().priority > state.tasks[current].unwrap().priority
        }) {
            state.save_current(hart, frame, mepc, TaskState::Ready, None);
            state.switch(hart, frame, current, SwitchReason::Wake);
        }
    });
}

fn validate_specs(specs: &[TaskSpec]) {
    assert!(!specs.is_empty() && specs.len() <= MAX_TASKS);
    for (index, spec) in specs.iter().enumerate() {
        assert!(
            spec.cpu_budget_ticks.is_none_or(|budget| budget > 0),
            "CPU budget must be positive"
        );
        if let Some(irq) = spec.owned_irq {
            assert!(
                (1..64).contains(&irq),
                "IRQ cannot fit in notification mask"
            );
            assert!(
                specs[..index]
                    .iter()
                    .all(|other| other.owned_irq != Some(irq)),
                "IRQ has multiple owners"
            );
        }
        if let Some(region) = spec.mmio {
            crate::pmp::validate_mmio(region);
            if region == crate::task::MmioRegion::I2C {
                assert_eq!(index, 5, "I2C MMIO is reserved for the i2c_server task");
            }
            for other in &specs[..index] {
                if let Some(other) = other.mmio {
                    let end = region.start + region.size;
                    let other_end = other.start + other.size;
                    assert!(
                        end <= other.start || other_end <= region.start,
                        "overlapping MMIO grants"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
pub fn run(specs: &[TaskSpec]) -> Report {
    validate_specs(specs);
    let _interrupt_guard = InterruptGuard::new();
    assert!(!active(), "scheduler is already active");
    SMP_RUNNING.store(false, Ordering::Release);
    crate::trap::assert_ready();
    crate::pmp::activate(0, None);

    let first = with_state(|state| {
        *state = Scheduler::new();
        for (id, spec) in specs.iter().copied().enumerate() {
            state.tasks[id] = Some(Task::new(id, spec));
        }
        let index = state.next_ready(MAX_TASKS - 1, 0).expect("no ready task");
        assert!(state.assign_running(index, 0));
        let task = state.tasks[index].as_mut().expect("missing initial task");
        cpu::set_current_task(0, Some(index));
        cpu::set_last_task(0, index);
        *task
    });

    crate::pmp::activate(first.id, first.mmio);
    let (saved_timer, quantum_deadline) = crate::timer::start_scheduler_timer(0);
    with_state(|state| state.quantum_deadline_ticks[0] = quantum_deadline);
    ACTIVE.store(true, Ordering::Release);
    for spec in specs {
        if let Some(irq) = spec.owned_irq {
            crate::plic::set_enabled(irq, true);
        }
    }
    // SAFETY: Task::new validated the entry and initialized the aligned stack;
    // the trap vector and this task's PMP configuration are installed above.
    let returned =
        unsafe { crate::user::run_context(first.context.mepc, first.context.registers[2]) };
    ACTIVE.store(false, Ordering::Release);
    with_state(|state| {
        for task in state.tasks.iter_mut().flatten() {
            if let Some(irq) = task.owned_irq {
                if task.irq_in_flight {
                    crate::plic::complete(irq);
                    task.irq_in_flight = false;
                }
                crate::plic::set_enabled(irq, false);
            }
        }
    });
    crate::timer::restore_timer(saved_timer);
    crate::pmp::activate(0, None);
    cpu::set_current_task(0, None);

    assert_eq!(
        returned,
        TaskResult {
            cause: 0,
            detail: 0
        },
        "scheduler returned unexpectedly"
    );
    with_state(|state| {
        assert!(
            cpu::current_task(0).is_none(),
            "scheduler left a task running"
        );
        Report {
            tasks: state.tasks,
            status: state.status.expect("scheduler returned without a status"),
            #[cfg(test)]
            trace: state.trace,
            #[cfg(test)]
            trace_len: state.trace_len,
        }
    })
}

#[cfg(all(not(kani), not(test)))]
pub fn run_smp(specs: &[TaskSpec]) -> ! {
    use crate::platform::{Platform, PlatformHal};

    validate_specs(specs);
    assert!(!active(), "scheduler is already active");
    crate::trap::assert_ready();
    crate::pmp::activate(0, None);
    cpu::mark_active(0);
    with_state(|state| {
        *state = Scheduler::new();
        for (id, spec) in specs.iter().copied().enumerate() {
            state.tasks[id] = Some(Task::new(id, spec));
        }
    });

    let (_, deadline) = crate::timer::start_scheduler_timer(0);
    with_state(|state| state.quantum_deadline_ticks[0] = deadline);
    SMP_RUNNING.store(Platform::SMP_SUPPORTED, Ordering::Release);
    ACTIVE.store(true, Ordering::Release);
    for spec in specs {
        if let Some(irq) = spec.owned_irq {
            crate::plic::set_enabled(irq, true);
        }
    }
    if Platform::SMP_SUPPORTED {
        let launched = Platform::start_secondary();
        let mut started = false;
        if launched {
            for _ in 0..10_000_000 {
                if cpu::has_started_task(1) {
                    started = true;
                    break;
                }
                core::hint::spin_loop();
            }
        }
        if !started {
            SMP_RUNNING.store(false, Ordering::Release);
            crate::println!("secondary hart startup timed out; continuing on hart 0");
        }
    }
    run_hart(0)
}

#[cfg(not(kani))]
pub fn run_secondary() -> ! {
    let hart = cpu::hart_id();
    assert_eq!(hart, 1, "secondary entry must run on hart 1");
    assert!(
        active(),
        "secondary hart started before scheduler initialization"
    );
    crate::trap::assert_ready();
    let (_, deadline) = crate::timer::start_scheduler_timer(hart);
    with_state(|state| state.quantum_deadline_ticks[hart] = deadline);
    crate::timer::enable_hart_interrupts();
    #[cfg(feature = "platform-rp2350")]
    crate::platform::Platform::await_core1_release();
    crate::cpu::mark_active(hart);
    run_hart(hart)
}

#[cfg(not(kani))]
fn run_hart(hart: usize) -> ! {
    loop {
        let selected = with_state(|state| {
            let after = cpu::last_task(hart).unwrap_or(MAX_TASKS - 1);
            let next = state.next_ready(after, hart)?;
            assert!(state.assign_running(next, hart));
            let task = state.tasks[next].as_mut().expect("missing ready task");
            cpu::set_current_task(hart, Some(next));
            cpu::set_last_task(hart, next);
            #[cfg(feature = "platform-qemu")]
            if cpu::mark_first_task_started(hart) {
                crate::println!("SMP hart {} running task {}", hart, next);
            }
            #[cfg(feature = "platform-rp2350")]
            cpu::mark_first_task_started(hart);
            Some(*task)
        });
        if let Some(task) = selected {
            crate::pmp::activate(task.id, task.mmio);
            // SAFETY: The selected task has a validated entry and stack, is
            // exclusively Running on this hart, and its trap/PMP state is ready.
            unsafe {
                crate::user::run_saved(&task.context);
            }
        } else {
            if hart == 0 {
                crate::platform::Platform::watchdog_kick();
            }
            // SAFETY: The per-hart timer and trap vector are active, and no
            // scheduler lock is held while this hart waits for an interrupt.
            unsafe { asm!("wfi") };
        }
    }
}

pub fn reschedule(
    frame: &mut TrapFrame,
    mepc: usize,
    result: Option<TaskResult>,
    reason: SwitchReason,
) {
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        if let Some(result) = result {
            state.save_current(hart, frame, mepc, TaskState::Terminated, None);
            let task = state.tasks[current].as_mut().unwrap();
            task.result = Some(result);
            if let Some(irq) = task.owned_irq {
                if task.irq_in_flight {
                    crate::plic::complete(irq);
                    task.irq_in_flight = false;
                }
                crate::plic::set_enabled(irq, false);
            }
            crate::ipc::peer_terminated(&mut state.tasks, current);
            notify_hart_if_needed(state, hart);
        } else {
            if reason == SwitchReason::Yield {
                state.tasks[current].as_mut().unwrap().ticks_used_in_quantum = 0;
            }
            state.save_current(hart, frame, mepc, TaskState::Ready, None);
        }
        state.switch(hart, frame, current, reason);
    });
}

pub fn handle_ipc(frame: &mut TrapFrame, mepc: usize, send: bool, notify: bool) {
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        if notify {
            let task = state.tasks[current].as_ref().expect("missing running task");
            let irq = match task.cspace.irq(frame.registers[11]) {
                Ok(irq) => irq,
                Err(error) => {
                    frame.registers[10] = crate::ipc::capability_error(error);
                    return;
                }
            };
            if task.owned_irq != Some(irq) {
                frame.registers[10] = crate::ipc::COMBINED_INVALID;
                return;
            }
        }
        let action = if send {
            crate::ipc::send(&mut state.tasks, current, frame)
        } else if notify {
            crate::ipc::receive_or_notify(&mut state.tasks, current, frame)
        } else {
            crate::ipc::receive(&mut state.tasks, current, frame)
        };
        match action {
            crate::ipc::Action::Block(wait) => {
                state.tasks[current].as_mut().unwrap().ticks_used_in_quantum = 0;
                state.save_current(hart, frame, mepc, TaskState::Blocked, Some(wait));
                notify_hart_if_needed(state, hart);
                state.switch(hart, frame, current, SwitchReason::Block);
            }

            crate::ipc::Action::Continue { woken: Some(woken) }
                if state.tasks[woken].unwrap().priority
                    > state.tasks[current].unwrap().priority =>
            {
                state.save_current(hart, frame, mepc, TaskState::Ready, None);
                notify_hart_if_needed(state, hart);
                state.switch(hart, frame, current, SwitchReason::Wake);
            }
            crate::ipc::Action::Continue { .. } => {}
        }
    });
}

pub fn receive_timeout(frame: &mut TrapFrame, mepc: usize) {
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        let timeout_ms = frame.registers[11];
        let deadline = if timeout_ms == 0 {
            None
        } else {
            match sleep_deadline(
                crate::timer::time(),
                timeout_ms,
                crate::timer::timer_freq_hz(),
            ) {
                Some(deadline) => Some(deadline),
                None => {
                    frame.registers[10] = crate::ipc::INVALID;
                    return;
                }
            }
        };
        match crate::ipc::receive(&mut state.tasks, current, frame) {
            crate::ipc::Action::Block(Wait::Receive { sender: _ }) if timeout_ms == 0 => {
                frame.registers[10] = crate::ipc::TIMED_OUT;
            }
            crate::ipc::Action::Block(Wait::Receive { sender }) => {
                let Some(deadline) = deadline else {
                    unreachable!("positive receive timeout has a deadline")
                };
                state.tasks[current].as_mut().unwrap().ticks_used_in_quantum = 0;
                state.save_current(
                    hart,
                    frame,
                    mepc,
                    TaskState::Blocked,
                    Some(Wait::ReceiveTimeout { sender }),
                );
                state.tasks[current].as_mut().unwrap().wake_deadline_ticks = Some(deadline);
                notify_hart_if_needed(state, hart);
                state.switch(hart, frame, current, SwitchReason::Block);
            }
            crate::ipc::Action::Continue { woken: Some(woken) }
                if state.tasks[woken].unwrap().priority
                    > state.tasks[current].unwrap().priority =>
            {
                state.save_current(hart, frame, mepc, TaskState::Ready, None);
                notify_hart_if_needed(state, hart);
                state.switch(hart, frame, current, SwitchReason::Wake);
            }
            crate::ipc::Action::Continue { .. } => {}
            crate::ipc::Action::Block(_) => {
                unreachable!("receive returned an unexpected wait kind")
            }
        }
    });
}

pub fn send_timeout(frame: &mut TrapFrame, mepc: usize) {
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        let timeout_ms = frame.registers[15];
        let deadline = if timeout_ms == 0 {
            None
        } else {
            match sleep_deadline(
                crate::timer::time(),
                timeout_ms,
                crate::timer::timer_freq_hz(),
            ) {
                Some(deadline) => Some(deadline),
                None => {
                    frame.registers[10] = crate::ipc::INVALID;
                    return;
                }
            }
        };
        match crate::ipc::send(&mut state.tasks, current, frame) {
            crate::ipc::Action::Block(Wait::Send { .. }) if timeout_ms == 0 => {
                frame.registers[10] = crate::ipc::TIMED_OUT;
            }
            crate::ipc::Action::Block(wait @ Wait::Send { .. }) => {
                state.tasks[current].as_mut().unwrap().ticks_used_in_quantum = 0;
                state.save_current(hart, frame, mepc, TaskState::Blocked, Some(wait));
                state.tasks[current].as_mut().unwrap().wake_deadline_ticks = deadline;
                notify_hart_if_needed(state, hart);
                state.switch(hart, frame, current, SwitchReason::Block);
            }
            crate::ipc::Action::Continue { woken: Some(woken) }
                if state.tasks[woken].unwrap().priority
                    > state.tasks[current].unwrap().priority =>
            {
                state.save_current(hart, frame, mepc, TaskState::Ready, None);
                notify_hart_if_needed(state, hart);
                state.switch(hart, frame, current, SwitchReason::Wake);
            }
            crate::ipc::Action::Continue { .. } => {}
            crate::ipc::Action::Block(_) => {
                unreachable!("send returned an unexpected wait kind")
            }
        }
    });
}

pub fn wait_notify(frame: &mut TrapFrame, mepc: usize) {
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        let task = state.tasks[current].as_mut().unwrap();
        let irq = match task.cspace.irq(frame.registers[10]) {
            Ok(irq) => irq,
            Err(error) => {
                frame.registers[10] = crate::ipc::capability_error(error);
                return;
            }
        };
        if task.owned_irq != Some(irq) {
            frame.registers[10] = crate::ipc::INVALID;
            return;
        }
        if let crate::ipc::Action::Block(wait) = crate::ipc::wait_notify(task, frame) {
            task.ticks_used_in_quantum = 0;
            state.save_current(hart, frame, mepc, TaskState::Blocked, Some(wait));
            notify_hart_if_needed(state, hart);
            state.switch(hart, frame, current, SwitchReason::Block);
        }
    });
}

pub fn ack_irq(frame: &mut TrapFrame) {
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        let task = state.tasks[current].as_mut().unwrap();
        let irq = match task.cspace.irq(frame.registers[10]) {
            Ok(irq) => irq,
            Err(error) => {
                frame.registers[10] = crate::ipc::capability_error(error);
                return;
            }
        };
        if task.owned_irq != Some(irq) || !task.irq_in_flight {
            frame.registers[10] = crate::ipc::INVALID;
        } else {
            crate::plic::complete(irq);
            task.irq_in_flight = false;
            frame.registers[10] = crate::ipc::OK;
        }
    });
}

pub fn grant_capability(frame: &mut TrapFrame, mepc: usize) {
    let hart = cpu::hart_id();
    with_state(|state| {
        let current = current_task(hart);
        let source = state.tasks[current]
            .as_ref()
            .expect("missing running task")
            .cspace;
        let target = match source.endpoint(frame.registers[11], crate::cap::CapRights::SEND, false)
        {
            Ok(target) if target < MAX_TASKS && target != current => target,
            Ok(_) => {
                frame.registers[10] = crate::ipc::INVALID;
                return;
            }
            Err(error) => {
                frame.registers[10] = crate::ipc::capability_error(error);
                return;
            }
        };
        let Some(destination) = state.tasks[target].as_mut() else {
            frame.registers[10] = crate::ipc::INVALID;
            return;
        };
        if destination.state == TaskState::Terminated {
            frame.registers[10] = crate::ipc::PEER_GONE;
            return;
        }
        frame.registers[10] = match crate::cap::grant_capability(
            &source,
            frame.registers[10],
            &mut destination.cspace,
            frame.registers[12],
        ) {
            Ok(handle) => handle,
            Err(error) => crate::ipc::capability_error(error),
        };
        if frame.registers[10] < crate::cap::MAX_CAPS_PER_TASK {
            if let Some(sender) = crate::ipc::match_after_grant(&mut state.tasks, target) {
                notify_hart_if_needed(state, hart);
                let priority = state.tasks[current].unwrap().priority;
                if state.tasks[target].unwrap().priority > priority
                    || state.tasks[sender].unwrap().priority > priority
                {
                    state.save_current(hart, frame, mepc, TaskState::Ready, None);
                    state.switch(hart, frame, current, SwitchReason::Wake);
                }
            }
        }
    });
}

pub fn handle_external(hart: usize, frame: &mut TrapFrame, mepc: usize) {
    with_state(|state| {
        let current = current_task(hart);
        if let Some(woken) = state.claim_external() {
            notify_hart_if_needed(state, hart);
            if state.tasks[woken].unwrap().priority > state.tasks[current].unwrap().priority {
                state.save_current(hart, frame, mepc, TaskState::Ready, None);
                state.switch(hart, frame, current, SwitchReason::Wake);
            }
        }
    });
}

pub fn handle_idle_timer(hart: usize) {
    if hart == 0 {
        crate::platform::Platform::watchdog_kick();
    }
    with_state(|state| {
        let (quantum_due, woken) = state.advance_timer(hart, crate::timer::time());
        if quantum_due {
            state.record_quantum(hart, None);
        }
        if woken.is_some() {
            notify_hart_if_needed(state, hart);
        }
    });
}

pub fn handle_idle_external(hart: usize) {
    with_state(|state| {
        if state.claim_external().is_some() {
            notify_hart_if_needed(state, hart);
        }
    });
}

pub fn handle_software(hart: usize, frame: &mut TrapFrame, mepc: usize) {
    let Some(current) = cpu::current_task(hart) else {
        return;
    };
    with_state(|state| {
        let Some(next) = state.next_ready(cpu::last_task(hart).unwrap_or(current), hart) else {
            return;
        };
        if state.tasks[next].unwrap().priority > state.tasks[current].unwrap().priority {
            state.save_current(hart, frame, mepc, TaskState::Ready, None);
            state.switch(hart, frame, current, SwitchReason::Wake);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test_case]
    fn scheduler_accounting_counts_active_and_idle_quanta() {
        let before = cpu::tick_counters(0);
        let mut scheduler = Scheduler::new();
        let spec = TaskSpec {
            entry: crate::user::task_alpha as *const () as usize,
            priority: 1,
            mmio: None,
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: crate::cap::CSpace::EMPTY,
        };
        let mut active = Task::new(0, spec);
        active.state = TaskState::Running;
        active.running_hart = Some(0);
        scheduler.tasks[0] = Some(active);

        scheduler.record_quantum(0, Some(0));
        scheduler.record_quantum(0, None);

        let after = cpu::tick_counters(0);
        assert_eq!(after.0, before.0.saturating_add(2));
        assert_eq!(after.1, before.1.saturating_add(1));
        assert_eq!(scheduler.tasks[0].unwrap().run_ticks, 1);
    }

    #[test_case]
    fn notification_preserves_irq_above_native_rv32_word() {
        let mut registers = [0; 32];
        crate::ipc::write_notification(&mut registers, 10, (1u64 << 33) | 4);
        assert_eq!(registers[10], ((1u64 << 33) | 4) as usize);
        #[cfg(target_pointer_width = "32")]
        assert_eq!(registers[11], 2);
    }

    #[test_case]
    fn grant_wakes_newly_authorized_blocked_rendezvous() {
        use crate::cap::{CSpace, CapObject, CapRights, Capability};
        let spec = TaskSpec {
            entry: crate::user::task_alpha as *const () as usize,
            priority: 1,
            mmio: None,
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: CSpace::EMPTY,
        };
        let mut tasks = [None; MAX_TASKS];
        tasks[0] = Some(Task::new(0, spec));
        tasks[1] = Some(Task::new(1, spec));
        let receiver = tasks[0].as_mut().unwrap();
        receiver.state = TaskState::Blocked;
        receiver.waiting = Some(Wait::ReceiveOrNotify { sender: None });
        let sender = tasks[1].as_mut().unwrap();
        sender.state = TaskState::Blocked;
        sender.waiting = Some(Wait::Send { target: 0 });
        sender.context.registers[11..15].copy_from_slice(&[11, 22, 33, 44]);
        assert_eq!(crate::ipc::match_after_grant(&mut tasks, 0), None);
        let mut source = CSpace::EMPTY;
        source.slots[0] = Capability::new(
            CapObject::TaskEndpoint(1),
            CapRights::RECV.union(CapRights::GRANT),
        );
        crate::cap::grant_capability(&source, 0, &mut tasks[0].as_mut().unwrap().cspace, 2)
            .unwrap();
        assert_eq!(crate::ipc::match_after_grant(&mut tasks, 0), Some(1));
        assert_eq!(tasks[0].unwrap().state, TaskState::Ready);
        assert_eq!(tasks[0].unwrap().context.registers[10], 0);
        assert_eq!(
            &tasks[0].unwrap().context.registers[11..15],
            &[11, 22, 33, 44]
        );
        assert_eq!(tasks[1].unwrap().state, TaskState::Ready);
        assert_eq!(tasks[1].unwrap().context.registers[10], crate::ipc::OK);
    }

    #[test_case]
    fn combined_receive_preserves_sender_filter_and_notification_priority() {
        let spec = TaskSpec {
            entry: crate::user::task_alpha as *const () as usize,
            priority: 1,
            mmio: None,
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: crate::cap::test_cspace(),
        };
        let mut tasks = [None; MAX_TASKS];
        for (id, slot) in tasks.iter_mut().enumerate().take(3) {
            *slot = Some(Task::new(id, spec));
        }

        let mut frame = TrapFrame { registers: [0; 32] };
        tasks[0].as_mut().unwrap().pending_notifications = 1 << 10;
        tasks[1].as_mut().unwrap().state = TaskState::Blocked;
        tasks[1].as_mut().unwrap().waiting = Some(Wait::Send { target: 0 });
        for handle in [7, 4] {
            frame.registers[10] = handle;
            assert!(matches!(
                crate::ipc::receive_or_notify(&mut tasks, 0, &mut frame),
                crate::ipc::Action::Continue { woken: None }
            ));
            assert_eq!(frame.registers[10], crate::ipc::ERR_INVALID_CAP);
            assert_eq!(tasks[0].unwrap().pending_notifications, 1 << 10);
        }
        tasks[0].as_mut().unwrap().cspace.slots[6] = crate::cap::Capability::new(
            crate::cap::CapObject::TaskEndpoint(1),
            crate::cap::CapRights::SEND,
        );
        frame.registers[10] = 6;
        assert!(matches!(
            crate::ipc::receive_or_notify(&mut tasks, 0, &mut frame),
            crate::ipc::Action::Continue { woken: None }
        ));
        assert_eq!(frame.registers[10], crate::ipc::ERR_PERMISSION_DENIED);
        assert_eq!(tasks[0].unwrap().pending_notifications, 1 << 10);
        frame.registers[10] = 2;
        assert!(matches!(
            crate::ipc::receive_or_notify(&mut tasks, 0, &mut frame),
            crate::ipc::Action::Continue { woken: None }
        ));
        assert_eq!(frame.registers[10], usize::MAX);
        assert_eq!(frame.registers[11], 1 << 10);
        assert_eq!(tasks[0].unwrap().pending_notifications, 0);

        for invalid_sender in [0, 3] {
            frame.registers[10] = invalid_sender;
            assert!(matches!(
                crate::ipc::receive_or_notify(&mut tasks, 0, &mut frame),
                crate::ipc::Action::Continue { woken: None }
            ));
            assert_eq!(frame.registers[10], crate::ipc::COMBINED_INVALID);
            assert_ne!(frame.registers[10], usize::MAX);
        }
        frame.registers[10] = 0;
        assert!(matches!(
            crate::ipc::receive(&mut tasks, 0, &mut frame),
            crate::ipc::Action::Continue { woken: None }
        ));
        assert_eq!(frame.registers[10], crate::ipc::INVALID);

        frame.registers[10] = 2;
        assert!(matches!(
            crate::ipc::receive_or_notify(&mut tasks, 0, &mut frame),
            crate::ipc::Action::Block(Wait::ReceiveOrNotify { sender: Some(2) })
        ));
        tasks[2].as_mut().unwrap().state = TaskState::Blocked;
        tasks[2].as_mut().unwrap().waiting = Some(Wait::Send { target: 0 });
        tasks[2].as_mut().unwrap().context.registers[11..15].copy_from_slice(&[11, 22, 33, 44]);
        assert!(matches!(
            crate::ipc::receive_or_notify(&mut tasks, 0, &mut frame),
            crate::ipc::Action::Continue { woken: Some(2) }
        ));
        assert_eq!(frame.registers[10], 2);
        assert_eq!(&frame.registers[11..15], &[11, 22, 33, 44]);
        assert_eq!(tasks[1].unwrap().state, TaskState::Blocked);

        tasks[0].as_mut().unwrap().state = TaskState::Blocked;
        tasks[0].as_mut().unwrap().waiting = Some(Wait::ReceiveOrNotify { sender: Some(2) });
        frame.registers[10] = 0;
        assert!(matches!(
            crate::ipc::send(&mut tasks, 1, &mut frame),
            crate::ipc::Action::Block(Wait::Send { target: 0 })
        ));
        frame.registers[10] = 0;
        frame.registers[11] = 99;
        assert!(matches!(
            crate::ipc::send(&mut tasks, 2, &mut frame),
            crate::ipc::Action::Continue { woken: Some(0) }
        ));
        assert_eq!(tasks[0].unwrap().context.registers[10], 2);
        assert_eq!(tasks[0].unwrap().context.registers[11], 99);

        tasks[0].as_mut().unwrap().state = TaskState::Blocked;
        tasks[0].as_mut().unwrap().waiting = Some(Wait::ReceiveOrNotify { sender: Some(2) });
        tasks[1].as_mut().unwrap().state = TaskState::Terminated;
        crate::ipc::peer_terminated(&mut tasks, 1);
        assert_eq!(tasks[0].unwrap().state, TaskState::Blocked);
        tasks[2].as_mut().unwrap().state = TaskState::Terminated;
        crate::ipc::peer_terminated(&mut tasks, 2);
        assert_eq!(tasks[0].unwrap().state, TaskState::Ready);
        assert_eq!(
            tasks[0].unwrap().context.registers[10],
            crate::ipc::PEER_GONE
        );
        tasks[0].as_mut().unwrap().state = TaskState::Running;
        frame.registers[10] = crate::ipc::ANY;
        assert!(matches!(
            crate::ipc::receive_or_notify(&mut tasks, 0, &mut frame),
            crate::ipc::Action::Block(Wait::ReceiveOrNotify { sender: None })
        ));
        tasks[0].as_mut().unwrap().state = TaskState::Blocked;
        tasks[0].as_mut().unwrap().waiting = Some(Wait::ReceiveOrNotify { sender: None });
        crate::ipc::peer_terminated(&mut tasks, 2);
        assert_eq!(tasks[0].unwrap().state, TaskState::Blocked);
    }

    #[test_case]
    fn notification_wait_returns_and_clears_pending_bits() {
        let spec = TaskSpec {
            entry: crate::user::task_alpha as *const () as usize,
            priority: 1,
            mmio: None,
            owned_irq: Some(crate::plic::UART_IRQ),
            cpu_budget_ticks: None,
            cspace: crate::cap::CSpace::EMPTY,
        };
        let mut task = Task::new(0, spec);
        let mut frame = TrapFrame { registers: [0; 32] };
        assert!(matches!(
            crate::ipc::wait_notify(&mut task, &mut frame),
            crate::ipc::Action::Block(Wait::Notify)
        ));
        task.pending_notifications = 1 << crate::plic::UART_IRQ;
        assert!(matches!(
            crate::ipc::wait_notify(&mut task, &mut frame),
            crate::ipc::Action::Continue { woken: None }
        ));
        assert_eq!(frame.registers[10], 1 << crate::plic::UART_IRQ);
        assert_eq!(task.pending_notifications, 0);
        assert!(matches!(
            crate::ipc::wait_notify(&mut task, &mut frame),
            crate::ipc::Action::Block(Wait::Notify)
        ));
        task.owned_irq = None;
        assert!(matches!(
            crate::ipc::wait_notify(&mut task, &mut frame),
            crate::ipc::Action::Block(Wait::Notify)
        ));
    }

    #[test_case]
    fn selection_skips_blocked_and_terminated_tasks() {
        let mut scheduler = Scheduler::new();
        let spec = TaskSpec {
            entry: crate::user::task_alpha as *const () as usize,
            priority: 1,
            mmio: None,
            owned_irq: None,
            cpu_budget_ticks: None,
            cspace: crate::cap::CSpace::EMPTY,
        };
        for id in 0..MAX_TASKS {
            scheduler.tasks[id] = Some(Task::new(id, spec));
        }
        scheduler.tasks[1].as_mut().unwrap().priority = u8::MAX;
        scheduler.tasks[2].as_mut().unwrap().priority = u8::MAX;
        scheduler.tasks[2].as_mut().unwrap().state = TaskState::Blocked;
        scheduler.tasks[3].as_mut().unwrap().priority = u8::MAX;
        scheduler.tasks[3].as_mut().unwrap().state = TaskState::Terminated;
        for id in 4..MAX_TASKS {
            scheduler.tasks[id].as_mut().unwrap().state = TaskState::Terminated;
        }
        assert_eq!(scheduler.next_ready(0, 0), Some(1));

        scheduler.tasks[0].as_mut().unwrap().priority = u8::MAX;
        assert_eq!(scheduler.next_ready(0, 0), Some(1));
        assert_eq!(scheduler.next_ready(1, 0), Some(0));
        scheduler.tasks[0].as_mut().unwrap().state = TaskState::Blocked;
        scheduler.tasks[1].as_mut().unwrap().state = TaskState::Blocked;
        assert_eq!(scheduler.next_ready(1, 0), None);
    }
}

#[cfg(kani)]
mod verification {
    use super::*;

    #[kani::proof]
    fn snapshot_destination_stays_within_private_region() {
        let start: usize = kani::any();
        let end: usize = kani::any();
        let address: usize = kani::any();
        kani::assume(start <= end);
        let length = core::mem::size_of::<crate::task::TaskSnapshot>();
        if valid_snapshot_destination(start, end, address) {
            assert!(end - start >= length);
            assert!(address - start <= end - start - length);
        }
        assert_eq!(
            valid_snapshot_destination(start, end, start),
            end - start >= length
        );
    }

    fn task(
        id: usize,
        state: TaskState,
        priority: u8,
        waiting: Option<Wait>,
        wake_deadline_ticks: Option<u64>,
        ticks_used_in_quantum: u32,
    ) -> Task {
        Task {
            id,
            state,
            running_hart: if state == TaskState::Running {
                Some(0)
            } else {
                None
            },
            priority,
            context: crate::task::Context {
                registers: [0; 32],
                mepc: 0,
            },
            memory_start: 0,
            memory_end: 0,
            mmio: None,
            waiting,
            wake_deadline_ticks,
            cpu_budget_ticks: None,
            cspace: crate::cap::CSpace::EMPTY,
            ticks_used_in_quantum,
            ticks_used: 0,
            run_ticks: 0,
            pending_notifications: 0,
            owned_irq: None,
            irq_in_flight: false,
            result: None,
        }
    }

    #[kani::proof]
    fn selected_task_is_ready_and_has_highest_priority() {
        let mut scheduler = Scheduler::new();
        for id in 0..MAX_TASKS {
            let state: TaskState = kani::any();
            let priority: u8 = kani::any();
            scheduler.tasks[id] = Some(task(id, state, priority, None, None, 0));
        }
        let after: usize = kani::any();
        kani::assume(after < MAX_TASKS);

        match scheduler.next_ready(after, 0) {
            Some(selected) => {
                let selected_task = scheduler.tasks[selected].unwrap();
                assert_eq!(selected_task.state, TaskState::Ready);
                assert_eq!(selected_task.running_hart, None);
                for id in 0..MAX_TASKS {
                    let candidate = scheduler.tasks[id].unwrap();
                    if candidate.state == TaskState::Ready && candidate.running_hart.is_none() {
                        assert!(selected_task.priority >= candidate.priority);
                    }
                }
            }
            None => {
                for id in 0..MAX_TASKS {
                    let candidate = scheduler.tasks[id].unwrap();
                    assert!(
                        candidate.state != TaskState::Ready
                            || candidate.running_hart.is_some()
                            || candidate.owned_irq.is_some()
                    );
                }
            }
        }
    }

    #[kani::proof]
    fn task_running_on_at_most_one_hart() {
        let hart: usize = kani::any();
        kani::assume(hart < MAX_HARTS);
        let owner: Option<usize> = kani::any();
        if let Some(owner_hart) = owner {
            kani::assume(owner_hart < MAX_HARTS);
        }

        let mut scheduler = Scheduler::new();
        let mut candidate = task(0, TaskState::Ready, 1, None, None, 0);
        candidate.running_hart = owner;
        scheduler.tasks[0] = Some(candidate);
        if owner.is_some() {
            assert_ne!(scheduler.next_ready(MAX_TASKS - 1, hart), Some(0));
        }

        scheduler.tasks[0] = Some(task(0, TaskState::Ready, 1, None, None, 0));
        assert!(scheduler.assign_running(0, 0));
        assert!(!scheduler.assign_running(0, 1));
        let running = scheduler.tasks[0].unwrap();
        assert_eq!(running.state, TaskState::Running);
        assert_eq!(running.running_hart, Some(0));
    }

    #[kani::proof]
    fn expired_timer_wakes_ready_tasks_and_preserves_priority_without_overflow() {
        let now_ticks: u64 = kani::any();
        let milliseconds: usize = kani::any();
        let frequency_hz: u64 = kani::any();
        if let Some(deadline) = sleep_deadline(now_ticks, milliseconds, frequency_hz) {
            assert!(milliseconds > 0);
            assert!(frequency_hz > 0);
            assert!(deadline > now_ticks);
        }

        let mut scheduler = Scheduler::new();
        let priority_sleeping: u8 = kani::any();
        let priority_ready: u8 = kani::any();
        let ticks_used: u32 = kani::any();
        let wait = if kani::any::<bool>() {
            Wait::Sleep
        } else {
            Wait::Budget
        };
        let wake_deadline_ticks: u64 = kani::any();
        scheduler.tasks[0] = Some(task(
            0,
            TaskState::Blocked,
            priority_sleeping,
            Some(wait),
            Some(wake_deadline_ticks),
            ticks_used,
        ));
        scheduler.tasks[1] = Some(task(1, TaskState::Ready, priority_ready, None, None, 0));

        let before = scheduler.tasks[0].unwrap();
        scheduler.wake_expired(now_ticks);
        let actual = scheduler.tasks[0].unwrap();
        if wake_deadline_ticks <= now_ticks {
            assert_eq!(actual.state, TaskState::Ready);
            assert_eq!(actual.waiting, None);
            assert_eq!(actual.wake_deadline_ticks, None);
            assert_eq!(actual.ticks_used_in_quantum, 0);
        } else {
            assert_eq!(actual.state, before.state);
            assert_eq!(actual.waiting, before.waiting);
            assert_eq!(actual.wake_deadline_ticks, before.wake_deadline_ticks);
            assert_eq!(actual.ticks_used_in_quantum, before.ticks_used_in_quantum);
        }

        let selected = scheduler.next_ready(0, 0).unwrap();
        let selected_task = scheduler.tasks[selected].unwrap();
        assert_eq!(selected_task.state, TaskState::Ready);
        assert!(selected_task.priority >= priority_ready);
        if wake_deadline_ticks <= now_ticks {
            assert!(selected_task.priority >= priority_sleeping);
        }
    }
}
