# System-call ABI

**REQ-SYS-001.**
An `ecall` from U-mode selects the operation in `a7`. `a0..a4` are native
`usize` words; only inputs and outputs specified below have defined ABI
meaning. IPC copies `a1..a4` verbatim. `ANY = usize::MAX`; in examples below
`MAX` means `usize::MAX` on the current architecture. Task IDs are 0–3.

| `a7` | Name | Inputs | Return and postcondition |
|---:|---|---|---|
| 2 | `SYS_EXIT` | `a0`: exit detail | Does not return to the task. Terminates it with `TaskResult { cause: 0, detail: a0 }`, releases its IRQ if necessary, and wakes affected IPC waiters. |
| 3 | `SYS_YIELD` | None | With an active scheduler, makes the task ready and selects again by priority and round-robin; `a0` is not set by the syscall. Without an active scheduler it simply returns. |
| 4 | `SYS_SEND` | `a0`: destination ID; `a1..a4`: payload | `a0 = 0` after a matching receiver accepts the message; otherwise blocks until accepted or the peer terminates. Errors are listed below. |
| 5 | `SYS_RECV` | `a0`: sender ID or `ANY` | `a0 = sender ID`, `a1..a4 = payload`; otherwise blocks for a matching sender. If `ANY` has no other live task, returns `PEER_GONE`. |
| 6 | `SYS_WAIT_NOTIFY` | None | Returns the nonzero pending mask in `a0` and clears it, or blocks until an IRQ notification can be delivered. |
| 7 | `SYS_ACK_IRQ` | `a0`: IRQ number | `a0 = 0` and the PLIC claim is completed only when this task owns that IRQ and it is in flight. Otherwise returns `INVALID`. |
| 8 | `SYS_RECV_OR_NOTIFY` | `a0`: sender ID or `ANY` | A pending notification takes precedence: `a0 = MAX`, `a1 = mask`, and the mask is cleared. Otherwise behaves like receive and returns the sender and payload, or blocks for either event. Unlike ordinary receive, `ANY` with no live peer waits for a possible notification. |
| 9 | `SYS_GET_TICKS` | None | Returns the platform's monotonic `timer_now_ticks()` counter. RV64 returns all 64 bits in `a0`; RV32 returns the low 32 bits in `a0` and high 32 bits in `a1`. This syscall does not require an active scheduler. |
| 10 | `SYS_SLEEP_MS` | `a0`: duration in milliseconds | With an active scheduler, `a0 = 0` yields without blocking; a positive duration blocks until its timer deadline and then returns `a0 = 0`. An unrepresentable duration or deadline returns `INVALID` without blocking. Without an active scheduler it returns `UNAVAILABLE`. |
| 11 | `SYS_TASK_INFO` | `a0`: task slot; `a1`: writable output address | For an authorized diagnostic task, copies the fixed `TaskSnapshot` described below and returns `0`. |

Syscalls 4–8, 10 and 11 require an active scheduler; otherwise they return
`UNAVAILABLE` in `a0`. For a positive sleep, milliseconds are converted to
platform ticks using `ceil(ms * timer_freq_hz() / 1000)` and added to
`timer_now_ticks()` with checked arithmetic. A conversion or addition overflow
returns `INVALID`. Zero milliseconds is equivalent to `SYS_YIELD` and never
sets a timer wait deadline. A specific peer for send or receive must be
another existing task.
For receive-or-notify, a pending notification is returned before the sender
filter is checked, even if that filter is invalid.

## Error values in `a0`

**REQ-SYS-002.**
| Value | Name | When returned |
|---|---|---|
| `MAX` | `INVALID` | Send or ordinary receive names self, an out-of-range ID, or an unused slot; ACK names an IRQ not owned by the caller or not in flight; sleep duration conversion or deadline arithmetic overflows. |
| `MAX - 1` | `PEER_GONE` | A specified peer is terminated, or a blocked IPC wait is woken due to peer termination; ordinary receive with `ANY` has no other live peer. |
| `MAX - 2` | `UNAVAILABLE` | A syscall numbered 4–8, 10 or 11 is invoked outside an active scheduler. |
| `MAX - 3` | `COMBINED_INVALID` | Receive-or-notify has no pending notification and its sender filter names self, an out-of-range ID, or an unused slot. |
| `MAX - 4` | `NOT_FOUND` | `SYS_TASK_INFO` names an unoccupied slot. |
| `MAX - 5` | `DENIED` | The caller lacks the task-inspection capability. |

For `SYS_RECV_OR_NOTIFY`, `MAX` is the notification discriminator, not
`INVALID`; the mask is in `a1`. Error returns do not define payload registers.
Notification masks and error values must be interpreted according to the
specific syscall.

## Task introspection

**REQ-SYS-004.** `SYS_TASK_INFO` is available only to tasks whose kernel-side
`TaskSpec` explicitly grants task inspection. The kernel checks authorization
before the index or output address. An index at least `MAX_TASKS` returns
`INVALID`; an unoccupied slot returns `NOT_FOUND`. Terminated tasks remain
occupied. A destination whose entire snapshot does not fit in the caller's
private writable task region, including arithmetic overflow, terminates the
caller as a store access violation with cause 7 and the destination as detail.
MMIO grants and other tasks' memory are never valid destinations. The copy
may be unaligned and exposes no kernel pointers or saved registers.

The `#[repr(C)]` snapshot consists of six consecutive `u64` fields in this
order: `id`, `state`, `priority`, `ticks_used`, `wake_deadline_ticks`,
`pmp_region_count`. State is 0 Ready, 1 Running, 2 Blocked, or 3 Terminated.
`ticks_used` counts scheduler quantum expirations while the task was running,
not elapsed hardware ticks or precise CPU time; it saturates at `u64::MAX`.
The deadline is zero when absent. The region count includes shared code,
private memory and an optional MMIO grant, excluding the catch-all deny entry.

**REQ-SYS-003.** No syscall numbered 1 exists. Any unrecognized `a7` terminates the U-mode task
with `TaskResult { cause: MAX, detail: a7 }`. For a U-mode exception other
than access faults 1, 5, and 7, the result is
`TaskResult { cause: MAX, detail: mcause }`; access faults instead report
`cause: mcause, detail: mtval`. A kernel-mode unexpected trap panics.
