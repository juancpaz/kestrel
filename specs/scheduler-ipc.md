# Scheduler, IPC, and notifications

## Tasks and transitions

**REQ-SCHED-001.**
The scheduler has at most seven task slots, with IDs assigned in input order
starting at zero. Each task has a `u8` priority, saved native-word register
context and `mepc`, optional MMIO and IRQ ownership, and one wait reason. A
task also carries an optional `cpu_budget_ticks: u32`, a
`ticks_used_in_quantum: u32` counter, and an optional absolute
`wake_deadline_ticks: u64`.
IRQ owners must be unique and their IRQs must fit the 64-bit notification mask.
Each task also records a saturating `u64` count of scheduler quantum
expirations while it is running; this is not precise elapsed CPU time.

| From | To | Trigger |
|---|---|---|
| New | Ready | The kernel constructs a task from a valid `TaskSpec`. |
| Ready | Running | The scheduler selects the task. |
| Running | Ready | Timer preemption, yield, or immediate rescheduling after waking a higher-priority task. The scheduler may immediately select the same task. |
| Running | Blocked | Send, timed send, receive, timed receive, receive-or-notify, or notification wait cannot complete immediately; a positive `SYS_SLEEP_MS`; or CPU-budget throttling. |
| Blocked | Ready | A matching IPC rendezvous, eligible IRQ notification, peer-termination error, or expired timer deadline completes the wait. |
| Running | Terminated | Exit syscall, unrecognized syscall, or U-mode exception. |

There is no transition out of `Terminated` in a scheduler run. An IRQ alone
does not unblock a task waiting in ordinary send or receive; its bit remains
pending for a later notification wait.

## Selection and liveness

**REQ-SCHED-002.**
The scheduler selects the ready task with the highest numeric priority
(`0..=255`). Equal-priority tasks are scanned round-robin starting after the
previous task's ID. A timer interrupt reschedules; the configured scheduler
interval is `timer_freq_hz() / 100` ticks (10 ms on QEMU `virt`). Yield
reschedules but does not let a lower-priority ready task outrank the caller.
When IPC or an IRQ wakes a task, it preempts the current task immediately
only if its priority is strictly higher. Equal priorities rotate on a later
rescheduling event.

**REQ-TIME-003.** `SYS_SLEEP_MS` uses the platform's monotonic `timer_now_ticks()` value.
Positive milliseconds convert to ticks with ceiling division by 1000, then
form an absolute deadline using checked addition. A blocked sleeper is made
ready when `now_ticks >= wake_deadline_ticks`; the scheduler programs the
hardware comparator to the earlier of the next scheduler quantum and the
nearest future task deadline. A deadline that expires before the next quantum
wakes its task then; it preempts the current task only when the woken task has
strictly higher priority. `SYS_SLEEP_MS(0)` is a voluntary yield and does not
block.

**REQ-TIME-004.** At each scheduler-quantum deadline, a running task with a CPU budget accrues
one `ticks_used_in_quantum`. On reaching its `cpu_budget_ticks`, the kernel
preempts it and throttles it as `Blocked` until the next quantum deadline.
The budget counter is reset when that deadline wakes the task. Voluntary
yield, sleep, and completed IPC/notification waits also clear the counter.
This gives other ready tasks an execution opportunity even when the
budget-limited task has the highest priority.

**REQ-SCHED-003.** When no task is ready, the scheduler waits in `wfi` if a blocked IRQ owner is
waiting for notifications/receive-or-notify or if a blocked task has a future
timer deadline. Before `wfi`, it programs the comparator to the nearest
relevant deadline; timer delivery therefore wakes sleepers and releases
budget-throttled tasks. With no ready task, IRQ wait, or future timer deadline,
at least one blocked task yields `RunStatus::Deadlocked`; no ready or blocked
task yields `RunStatus::Completed`. This is a deterministic check of current
states, not a general deadlock detector or guarantee of progress in IRQ waits.

## Synchronous IPC

**REQ-IPC-001.**
IPC is a synchronous, L4-style rendezvous: send transfers four register words
to a matching blocked receiver or blocks the sender with those words in its
saved context. Receive consumes a matching blocked sender or blocks. Send
success means the message was delivered, not that the recipient replied.
Replies are separate sends and can themselves block. There are no message
queues or implicit reply capabilities; `SYS_RECV_TIMEOUT` and
`SYS_SEND_TIMEOUT` provide bounded timer deadlines for individual rendezvous.

**REQ-IPC-002.** A receive may filter by a sender capability or use `usize::MAX`
for any sender with a `RECV` capability in the caller's CSpace. A successful
receive returns the lowest local handle with `RECV` for that sender. If
multiple blocked authorized senders match, the lowest task ID wins. Invalid
capabilities, the caller itself, and unused task slots produce an invalid-peer error; a terminated
peer produces `PEER_GONE`. When a task terminates, blocked senders targeting
it and blocked filtered receivers waiting for it wake with `PEER_GONE`.
An ordinary any-sender receiver also wakes with `PEER_GONE` when no other
live authorized task remains. An any-sender receive-or-notify remains waiting for a
possible notification instead. A filtered receive-or-notify wakes with the
peer error when its selected sender terminates.
When a grant adds a `RECV` capability to a task already blocked in an
any-sender receive, the kernel immediately matches the lowest-ID eligible
blocked sender, if any, and wakes both parties.

**REQ-IPC-006.** `SYS_RECV_TIMEOUT` applies the same local-handle and `RECV`
authorization as `SYS_RECV`. It first consumes a matching blocked sender; if
none is available, a zero timeout returns `TIMED_OUT`, while a positive timeout
blocks until a message, peer termination, or its checked absolute deadline.
Message arrival and timeout completion are serialized by `KernelLock`, so one
outcome wins and the other cannot overwrite it. On timeout, `a0` is
`TIMED_OUT`; on receive, the returned sender handle and payload match the
ordinary receive ABI. Timer expiry makes the task ready and programs the next
nearest deadline as for `SYS_SLEEP_MS`.

**REQ-IPC-007.** `SYS_SEND_TIMEOUT` uses ordinary send authorization and
rendezvous matching. If no receiver is ready, zero timeout returns `TIMED_OUT`
and a positive timeout blocks only until delivery, peer termination or the
deadline. An expired send is removed from the rendezvous and cannot be
delivered later. These transitions are serialized by `KernelLock`.

## External interrupts and notifications

**REQ-IPC-003.**
The kernel claims an external IRQ and sets `1 << irq` in its owner's pending
mask. An IRQ is in flight until the owner acknowledges it; the kernel does
not complete the claim at delivery. The owner must service the device and
invoke `SYS_ACK_IRQ`; exit also completes any in-flight claim and disables the
source. IRQ notification waits and acknowledgements require an `IRQ_CLAIM`
capability for the IRQ and the existing exclusive ownership. A claim without a live owner or a second in-flight claim violates a
kernel assertion.

**REQ-IPC-004.** `SYS_WAIT_NOTIFY` consumes the pending mask or blocks. A combined wait
prioritizes an already pending mask over an already waiting IPC sender;
otherwise it blocks for a matching sender or an IRQ. IRQ delivery wakes only
notification or combined waiters, and the selected event and registers follow
[the ABI](syscalls.md). Notifications are bits, not a counted event queue.

**REQ-IPC-005.** The U-mode UART server waits with `SYS_RECV_OR_NOTIFY`, drains RX into a
64-byte circular buffer, acknowledges the platform's UART IRQ, and serves blocking readers in
FIFO order. Its 4-slot reader FIFO stores local sender capability handles. WRITE and READ are
IPC commands 1 and 2; command 3 stops the server only when no readers are pending. Command 4
is a nonblocking one-byte poll: it returns a buffered byte immediately or replies with status
zero and byte zero when RX is empty, without adding the client to the reader FIFO. Replies use
`a1` as status (0 success, `usize::MAX` invalid request, or `usize::MAX - 1` RX overrun) and
`a2` as written length or received byte. This poll operation lets a monitoring client check
for cancellation between scheduler sleeps without leaving a pending reader that could block
subsequent UART writes.
An overrun indication is delivered before buffered bytes and is cleared after
successful delivery. UART protocol status values are separate from the
kernel IPC return codes.
