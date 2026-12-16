//! Synchronous register IPC: send returns zero, receive returns a local handle.
//! Payloads occupy a1..a4; errors occupy values outside the task ID range.
//! SYS_WAIT_NOTIFY returns and clears the pending IRQ bit mask, or blocks.
//! SYS_ACK_IRQ accepts only the caller's claimed, in-flight IRQ.
//! SYS_RECV_OR_NOTIFY accepts the same sender filter as SYS_RECV, or returns
//! NOTIFICATION and the pending hardware notification mask in a1 (and a2 on RV32).
//! Its invalid-sender error is COMBINED_INVALID, distinct from NOTIFICATION.

use crate::task::{Task, TaskState, Wait, MAX_TASKS};
use crate::trap::TrapFrame;

pub const ANY: usize = usize::MAX;
pub const INVALID: usize = usize::MAX;
pub const PEER_GONE: usize = usize::MAX - 1;
pub const UNAVAILABLE: usize = usize::MAX - 2;
pub const NOTIFICATION: usize = usize::MAX;
pub const COMBINED_INVALID: usize = usize::MAX - 3;
pub const CAP_SPACE_FULL: usize = usize::MAX - 3;
pub const NOT_FOUND: usize = usize::MAX - 4;
pub const ERR_PERMISSION_DENIED: usize = usize::MAX - 5;
pub const ERR_INVALID_CAP: usize = usize::MAX - 6;
#[cfg(feature = "platform-qemu")]
pub const ERR_UNSUPPORTED: usize = usize::MAX - 7;
pub const TIMED_OUT: usize = usize::MAX - 8;
pub const OK: usize = 0;

pub fn capability_error(error: crate::cap::CapError) -> usize {
    match error {
        crate::cap::CapError::Invalid => ERR_INVALID_CAP,
        crate::cap::CapError::Denied => ERR_PERMISSION_DENIED,
        crate::cap::CapError::Full => CAP_SPACE_FULL,
    }
}

pub enum Action {
    Continue { woken: Option<usize> },
    Block(Wait),
}

pub fn write_notification(registers: &mut [usize; 32], first: usize, mask: u64) {
    registers[first] = mask as usize;
    #[cfg(target_pointer_width = "32")]
    {
        registers[first + 1] = (mask >> 32) as usize;
    }
}

pub fn wait_notify(task: &mut Task, frame: &mut TrapFrame) -> Action {
    if task.pending_notifications != 0 {
        write_notification(&mut frame.registers, 10, task.pending_notifications);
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
    let target = match tasks[current]
        .as_ref()
        .expect("missing current task")
        .cspace
        .endpoint(frame.registers[10], crate::cap::CapRights::SEND, true)
    {
        Ok(target) => target,
        Err(error) => {
            frame.registers[10] = capability_error(error);
            return Action::Continue { woken: None };
        }
    };
    if let Some(error) = peer_error(tasks, current, target) {
        frame.registers[10] = error;
        return Action::Continue { woken: None };
    }

    let receiver = tasks[target].as_mut().unwrap();
    let sender_handle = receiver.cspace.receiver_handle(current).filter(|_| {
        receiver.state == TaskState::Blocked
            && matches!(
                receiver.waiting,
                Some(
                    Wait::Receive { sender }
                        | Wait::ReceiveTimeout { sender }
                        | Wait::ReceiveOrNotify { sender }
                )
                    if sender.is_none() || sender == Some(current)
            )
    });
    if let Some(sender_handle) = sender_handle {
        receiver.context.registers[10] = sender_handle;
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
        let peer = match tasks[current]
            .as_ref()
            .expect("missing current task")
            .cspace
            .endpoint(requested, crate::cap::CapRights::RECV, true)
        {
            Ok(peer) => peer,
            Err(error) => {
                frame.registers[10] = capability_error(error);
                return Action::Continue { woken: None };
            }
        };
        if let Some(error) = peer_error(tasks, current, peer) {
            frame.registers[10] = error;
            return Action::Continue { woken: None };
        }
        Some(peer)
    };

    // Matching blocked senders are selected deterministically by task ID.
    let pending = tasks.iter().enumerate().find_map(|(id, task)| {
        let task = task.as_ref()?;
        (task.state == TaskState::Blocked
            && task.waiting == Some(Wait::Send { target: current })
            && tasks[current]
                .as_ref()
                .unwrap()
                .cspace
                .receiver_handle(id)
                .is_some()
            && (sender.is_none() || sender == Some(id)))
        .then_some(id)
    });

    if let Some(id) = pending {
        frame.registers[10] = tasks[current]
            .as_ref()
            .unwrap()
            .cspace
            .receiver_handle(id)
            .unwrap();
        let source = tasks[id].as_mut().unwrap();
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
                && tasks[current]
                    .as_ref()
                    .unwrap()
                    .cspace
                    .receiver_handle(id)
                    .is_some()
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
    if frame.registers[10] != ANY {
        if let Err(error) =
            task.cspace
                .endpoint(frame.registers[10], crate::cap::CapRights::RECV, true)
        {
            frame.registers[10] = capability_error(error);
            return Action::Continue { woken: None };
        }
    }
    if task.pending_notifications != 0 {
        frame.registers[10] = NOTIFICATION;
        write_notification(&mut frame.registers, 11, task.pending_notifications);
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

pub fn match_after_grant(tasks: &mut [Option<Task>; MAX_TASKS], receiver: usize) -> Option<usize> {
    let task = tasks[receiver].as_ref()?;
    if task.state != TaskState::Blocked
        || !matches!(
            task.waiting,
            Some(
                Wait::Receive { sender: None }
                    | Wait::ReceiveTimeout { sender: None }
                    | Wait::ReceiveOrNotify { sender: None }
            )
        )
    {
        return None;
    }
    let (sender, handle) = tasks.iter().enumerate().find_map(|(id, candidate)| {
        let candidate = candidate.as_ref()?;
        if candidate.state != TaskState::Blocked
            || candidate.waiting != Some(Wait::Send { target: receiver })
        {
            return None;
        }
        task.cspace.receiver_handle(id).map(|handle| (id, handle))
    })?;
    let registers = &tasks[sender].as_ref().unwrap().context.registers;
    let payload = [registers[11], registers[12], registers[13], registers[14]];
    let sending = tasks[sender].as_mut().unwrap();
    sending.context.registers[10] = OK;
    sending.waiting = None;
    sending.wake_deadline_ticks = None;
    sending.ticks_used_in_quantum = 0;
    sending.state = TaskState::Ready;
    let receiving = tasks[receiver].as_mut().unwrap();
    receiving.context.registers[10] = handle;
    receiving.context.registers[11..15].copy_from_slice(&payload);
    receiving.waiting = None;
    receiving.wake_deadline_ticks = None;
    receiving.ticks_used_in_quantum = 0;
    receiving.state = TaskState::Ready;
    Some(sender)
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
                | Wait::ReceiveTimeout {
                    sender: Some(sender),
                }
                | Wait::ReceiveOrNotify {
                    sender: Some(sender),
                },
            ) => sender == exited,
            Some(Wait::Receive { sender: None }) => {
                !tasks.iter().enumerate().any(|(other, task)| {
                    other != id
                        && tasks[id]
                            .as_ref()
                            .unwrap()
                            .cspace
                            .receiver_handle(other)
                            .is_some()
                        && task
                            .as_ref()
                            .is_some_and(|task| task.state != TaskState::Terminated)
                })
            }
            Some(Wait::ReceiveTimeout { sender: None }) => {
                !tasks.iter().enumerate().any(|(other, task)| {
                    other != id
                        && tasks[id]
                            .as_ref()
                            .unwrap()
                            .cspace
                            .receiver_handle(other)
                            .is_some()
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
                running_hart: None,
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
                cspace: crate::cap::CSpace::EMPTY,
                ticks_used_in_quantum: 0,
                ticks_used: 0,
                run_ticks: 0,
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
                } | Wait::ReceiveTimeout {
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
                kani::assume(waiting != Some(Wait::ReceiveTimeout { sender: None }));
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
