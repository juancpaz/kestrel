//! Synchronous register IPC: send returns zero, receive returns the sender ID.
//! Payloads occupy a1..a4; errors occupy values outside the task ID range.
//! SYS_WAIT_NOTIFY returns and clears the pending IRQ bit mask, or blocks.
//! SYS_ACK_IRQ accepts only the caller's claimed, in-flight IRQ.
//! SYS_RECV_OR_NOTIFY accepts the same sender filter as SYS_RECV, or returns
//! NOTIFICATION and the pending hardware notification mask in a1.
//! Its invalid-sender error is COMBINED_INVALID, distinct from NOTIFICATION.

use crate::task::{Task, TaskState, Wait, MAX_TASKS};
use crate::trap::TrapFrame;

pub const ANY: usize = usize::MAX;
pub const INVALID: usize = usize::MAX;
pub const PEER_GONE: usize = usize::MAX - 1;
pub const UNAVAILABLE: usize = usize::MAX - 2;
pub const NOTIFICATION: usize = usize::MAX;
pub const COMBINED_INVALID: usize = usize::MAX - 3;
pub const NOT_FOUND: usize = usize::MAX - 4;
pub const DENIED: usize = usize::MAX - 5;
pub const OK: usize = 0;

pub enum Action {
    Continue { woken: Option<usize> },
    Block(Wait),
}

pub fn wait_notify(task: &mut Task, frame: &mut TrapFrame) -> Action {
    if task.pending_notifications != 0 {
        frame.registers[10] = task.pending_notifications;
        task.pending_notifications = 0;
        Action::Continue { woken: None }
    } else {
        Action::Block(Wait::Notify)
    }
}

fn peer_error(tasks: &[Option<Task>; MAX_TASKS], current: usize, peer: usize) -> Option<usize> {
    if peer >= MAX_TASKS || peer == current || tasks[peer].is_none() {
        Some(INVALID)
    } else if tasks[peer].as_ref().unwrap().state == TaskState::Terminated {
        Some(PEER_GONE)
    } else {
        None
    }
}

pub fn send(
    tasks: &mut [Option<Task>; MAX_TASKS],
    current: usize,
    frame: &mut TrapFrame,
) -> Action {
    let target = frame.registers[10];
    if let Some(error) = peer_error(tasks, current, target) {
        frame.registers[10] = error;
        return Action::Continue { woken: None };
    }

    let receiver = tasks[target].as_mut().unwrap();
    if receiver.state == TaskState::Blocked
        && matches!(
            receiver.waiting,
            Some(Wait::Receive { sender } | Wait::ReceiveOrNotify { sender })
                if sender.is_none() || sender == Some(current)
        )
    {
        receiver.context.registers[10] = current;
        receiver.context.registers[11..15].copy_from_slice(&frame.registers[11..15]);
        receiver.waiting = None;
        receiver.wake_deadline_ticks = None;
        receiver.ticks_used_in_quantum = 0;
        receiver.state = TaskState::Ready;
        frame.registers[10] = OK;
        Action::Continue {
            woken: Some(target),
        }
    } else {
        Action::Block(Wait::Send { target })
    }
}

pub fn receive(
    tasks: &mut [Option<Task>; MAX_TASKS],
    current: usize,
    frame: &mut TrapFrame,
) -> Action {
    let requested = frame.registers[10];
    let sender = if requested == ANY {
        None
    } else {
        if let Some(error) = peer_error(tasks, current, requested) {
            frame.registers[10] = error;
            return Action::Continue { woken: None };
        }
        Some(requested)
    };

    // Matching blocked senders are selected deterministically by task ID.
    let pending = tasks.iter().enumerate().find_map(|(id, task)| {
        let task = task.as_ref()?;
        (task.state == TaskState::Blocked
            && task.waiting == Some(Wait::Send { target: current })
            && (sender.is_none() || sender == Some(id)))
        .then_some(id)
    });

    if let Some(id) = pending {
        let source = tasks[id].as_mut().unwrap();
        frame.registers[10] = id;
        frame.registers[11..15].copy_from_slice(&source.context.registers[11..15]);
        source.context.registers[10] = OK;
        source.waiting = None;
        source.wake_deadline_ticks = None;
        source.ticks_used_in_quantum = 0;
        source.state = TaskState::Ready;
        Action::Continue { woken: Some(id) }
    } else if sender.is_none()
        && !tasks.iter().enumerate().any(|(id, task)| {
            id != current
                && task
                    .as_ref()
                    .is_some_and(|task| task.state != TaskState::Terminated)
        })
    {
        frame.registers[10] = PEER_GONE;
        Action::Continue { woken: None }
    } else {
        Action::Block(Wait::Receive { sender })
    }
}

pub fn receive_or_notify(
    tasks: &mut [Option<Task>; MAX_TASKS],
    current: usize,
    frame: &mut TrapFrame,
) -> Action {
    let task = tasks[current].as_mut().expect("missing current task");
    if task.pending_notifications != 0 {
        frame.registers[10] = NOTIFICATION;
        frame.registers[11] = task.pending_notifications;
        task.pending_notifications = 0;
        return Action::Continue { woken: None };
    }

    let requested = frame.registers[10];
    match receive(tasks, current, frame) {
        Action::Block(Wait::Receive { sender }) => Action::Block(Wait::ReceiveOrNotify { sender }),
        Action::Continue { woken: None } if frame.registers[10] == INVALID => {
            frame.registers[10] = COMBINED_INVALID;
            Action::Continue { woken: None }
        }
        Action::Continue { woken: None }
            if requested == ANY && frame.registers[10] == PEER_GONE =>
        {
            Action::Block(Wait::ReceiveOrNotify { sender: None })
        }
        action => action,
    }
}

pub fn peer_terminated(tasks: &mut [Option<Task>; MAX_TASKS], exited: usize) {
    for id in 0..MAX_TASKS {
        let wait = match tasks[id].as_ref() {
            Some(task) if task.state == TaskState::Blocked => task.waiting,
            _ => continue,
        };
        let wake = match wait {
            Some(Wait::Send { target }) => target == exited,
            Some(
                Wait::Receive {
                    sender: Some(sender),
                }
                | Wait::ReceiveOrNotify {
                    sender: Some(sender),
                },
            ) => sender == exited,
            Some(Wait::Receive { sender: None }) => {
                !tasks.iter().enumerate().any(|(other, task)| {
                    other != id
                        && task
                            .as_ref()
                            .is_some_and(|task| task.state != TaskState::Terminated)
                })
            }
            Some(Wait::ReceiveOrNotify { sender: None }) => false,
            Some(Wait::Notify) => false,
            Some(Wait::Sleep | Wait::Budget) => false,
            None => panic!("Blocked task has no IPC wait"),
        };
        if wake {
            let task = tasks[id].as_mut().unwrap();
            task.context.registers[10] = PEER_GONE;
            task.waiting = None;
            task.wake_deadline_ticks = None;
            task.ticks_used_in_quantum = 0;
            task.state = TaskState::Ready;
        }
    }

    #[cfg(kani)]
    mod verification {
        use super::*;

        fn task(id: usize, state: TaskState, waiting: Option<Wait>) -> Task {
            Task {
                id,
                state,
                priority: 0,
                context: crate::task::Context {
                    registers: [0; 32],
                    mepc: 0,
                },
                memory_start: 0,
                memory_end: 0,
                mmio: None,
                waiting,
                wake_deadline_ticks: None,
                cpu_budget_ticks: None,
                can_inspect_tasks: false,
                ticks_used_in_quantum: 0,
                ticks_used: 0,
                pending_notifications: 0,
                owned_irq: None,
                irq_in_flight: false,
                result: None,
            }
        }

        fn waits_for_exited_peer(wait: Option<Wait>, exited: usize) -> bool {
            matches!(
                wait,
                Some(Wait::Send { target }) if target == exited
            ) || matches!(
                wait,
                Some(Wait::Receive {
                    sender: Some(sender)
                } | Wait::ReceiveOrNotify {
                    sender: Some(sender)
                }) if sender == exited
            )
        }

        #[kani::proof]
        fn terminating_peer_wakes_all_exclusive_ipc_waiters_with_peer_gone() {
            let exited: usize = kani::any();
            kani::assume(exited < MAX_TASKS);

            let mut tasks = [None; MAX_TASKS];
            for id in 0..MAX_TASKS {
                let state: TaskState = kani::any();
                let waiting: Option<Wait> = kani::any();
                kani::assume(state != TaskState::Blocked || waiting.is_some());
                kani::assume(waiting != Some(Wait::Receive { sender: None }));
                let mut candidate = task(id, state, waiting);
                if id == exited {
                    candidate.state = TaskState::Terminated;
                    candidate.waiting = None;
                }
                tasks[id] = Some(candidate);
            }

            let before = tasks;
            peer_terminated(&mut tasks, exited);

            for id in 0..MAX_TASKS {
                if id == exited {
                    continue;
                }
                let previous = before[id].unwrap();
                let actual = tasks[id].unwrap();
                if previous.state == TaskState::Blocked
                    && waits_for_exited_peer(previous.waiting, exited)
                {
                    assert_eq!(actual.state, TaskState::Ready);
                    assert_eq!(actual.waiting, None);
                    assert_eq!(actual.context.registers[10], PEER_GONE);
                } else {
                    assert_eq!(actual.state, previous.state);
                    assert_eq!(actual.waiting, previous.waiting);
                    assert_eq!(actual.context.registers[10], previous.context.registers[10]);
                }
            }
        }
    }
}
