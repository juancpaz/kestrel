# System-call ABI

**REQ-SYS-001.**
An `ecall` from U-mode selects the operation in `a7`. `a0..a4` are native
`usize` words; only inputs and outputs specified below have defined ABI
meaning. IPC copies `a1..a4` verbatim. `ANY = usize::MAX`; in examples below
`MAX` means `usize::MAX` on the current architecture. Task IDs are 0–6.
Syscalls may be issued concurrently by tasks on either supported hart. Their
shared task, capability, IPC and scheduling state transitions are serialized
by the single kernel lock; the lock is released before returning to U-mode or
waiting for an interrupt. `SYS_GET_TICKS` remains the platform's monotonic
hardware timer value; per-hart scheduling/preemption counters are kernel
accounting state and are not substituted for that ABI value.

| `a7` | Name | Inputs | Return and postcondition |
|---:|---|---|---|
| 2 | `SYS_EXIT` | `a0`: exit detail | Does not return to the task. Terminates it with `TaskResult { cause: 0, detail: a0 }`, releases its IRQ if necessary, and wakes affected IPC waiters. |
| 3 | `SYS_YIELD` | None | With an active scheduler, makes the task ready and selects again by priority and round-robin; `a0` is not set by the syscall. Without an active scheduler it simply returns. |
| 4 | `SYS_SEND` | `a0`: destination capability; `a1..a4`: payload | Requires `SEND`; returns zero after a matching receiver accepts the message, or blocks until acceptance or peer termination. |
| 5 | `SYS_RECV` | `a0`: sender capability or `ANY` | Requires `RECV` for the sender. Returns a caller-local sender capability handle in `a0`, payload in `a1..a4`, or blocks. `ANY` accepts only senders for which the caller has `RECV`; without any live authorized peer it returns `PEER_GONE`. |
| 6 | `SYS_WAIT_NOTIFY` | `a0`: IRQ capability | Requires `IRQ_CLAIM` for the caller's owned IRQ; returns and clears a pending 64-bit mask or blocks. On RV32 `a0` is the low half and `a1` the high half; on RV64 `a0` is the whole mask. |
| 7 | `SYS_ACK_IRQ` | `a0`: IRQ capability | Requires `IRQ_CLAIM`; returns zero and completes the claim only when the caller owns that IRQ and it is in flight. |
| 8 | `SYS_RECV_OR_NOTIFY` | `a0`: sender capability or `ANY`; `a1`: IRQ capability | Validates the IRQ capability and ownership and any specified sender capability first. A pending notification then takes precedence (`a0 = MAX`, `a1 = mask` on RV64; on RV32 `a1` and `a2` hold the low and high halves); otherwise receives from an authorized sender or waits for either event. |
| 9 | `SYS_GET_TICKS` | None | Returns the platform's monotonic `timer_now_ticks()` counter. RV64 returns all 64 bits in `a0`; RV32 returns the low 32 bits in `a0` and high 32 bits in `a1`. This syscall does not require an active scheduler. |
| 10 | `SYS_SLEEP_MS` | `a0`: duration in milliseconds | With an active scheduler, `a0 = 0` yields without blocking; a positive duration blocks until its timer deadline and then returns `a0 = 0`. An unrepresentable duration or deadline returns `INVALID` without blocking. Without an active scheduler it returns `UNAVAILABLE`. |
| 11 | `SYS_TASK_INFO` | `a0`: task slot; `a1`: writable output address; `a2`: SysInfo capability | Requires `SYSINFO` and copies the fixed `TaskSnapshot` described below, including the owning hart or `MAX` when the task is not running. On success, `a1` is the caller's hart at the same locked snapshot. |
| 12 | `SYS_CAP_GRANT` | `a0`: source capability; `a1`: destination endpoint capability; `a2`: requested rights mask | Requires `GRANT` on the source and `SEND` on the destination endpoint. Copies the source object with `requested & source` rights into the first free destination slot and returns its local handle. Returns `PEER_GONE` for a terminated destination, `CAP_SPACE_FULL` if no slot is free. |
| 13 | `SYS_SYSINFO` | `a0`: writable output address | Requires a `SysInfo` capability with `SYSINFO` in the caller's CSpace. Copies the fixed `SystemInfo`; an invalid output range returns `INVALID` without writing. |
| 14 | `SYS_CAP_INFO` | `a0`: target task ID; `a1`: target CSpace slot; `a2`: writable output address | Requires `SYSINFO`. Copies the fixed `CapSnapshot` for an occupied slot in any populated task slot; an invalid task ID or CSpace slot returns `INVALID`, an unpopulated task returns `NOT_FOUND`, an empty capability slot returns `ERR_INVALID_CAP`, and an invalid output range returns `INVALID` without writing. |
| 15 | `SYS_PMP_INFO` | `a0`: target task ID; `a1`: target PMP entry index; `a2`: writable output address | Requires `SYSINFO`. Copies the fixed `PmpRegionSnapshot` for an active entry configured for the target task; an invalid task ID or entry index returns `INVALID`, an unpopulated task or inactive entry returns `NOT_FOUND`, and an invalid output range returns `INVALID` without writing. |
| 16 | `SYS_BOOTSEL` | None | Requires a capability with `REBOOT` or `SYSINFO`. RP2350 safely enters the ROM USB bootloader and does not return; QEMU returns `ERR_UNSUPPORTED` without panicking. |
| 17 | `SYS_RECV_TIMEOUT` | `a0`: sender capability or `ANY`; `a1`: timeout in milliseconds | Like `SYS_RECV`, returns a caller-local sender handle and payload in `a0..a4`. If no message arrives before the deadline, returns `TIMED_OUT` in `a0`; zero milliseconds polls without blocking. |
| 18 | `SYS_SEND_TIMEOUT` | `a0`: destination capability; `a1..a4`: payload; `a5`: timeout in milliseconds | Like `SYS_SEND`, but returns `TIMED_OUT` if the message is not accepted before the deadline; zero milliseconds polls without blocking. |

Syscalls 4–8 and 10–18 require an active scheduler; otherwise they return
`UNAVAILABLE` in `a0`. For a positive sleep, milliseconds are converted to
platform ticks using `ceil(ms * timer_freq_hz() / 1000)` and added to
`timer_now_ticks()` with checked arithmetic. A conversion or addition overflow
returns `INVALID`. Zero milliseconds is equivalent to `SYS_YIELD` and never
sets a timer wait deadline. A specific peer for send or receive must be
another existing task. For receive-or-notify, the IRQ capability is checked
before pending notifications, as is any specific sender capability and its
`RECV` right. A pending notification takes precedence over checking whether
the authorized sender is a live peer.

**REQ-SYS-009.** `SYS_RECV_TIMEOUT` validates the sender capability and
`RECV` authority using the same rules as `SYS_RECV`, then waits for at most
the requested duration. The duration is converted to ticks with checked
ceiling arithmetic; an unrepresentable duration or deadline returns
`INVALID`. A zero duration checks for an already-blocked matching sender and
otherwise returns `TIMED_OUT` without blocking. A positive duration that
expires returns `TIMED_OUT`; a matching rendezvous or peer termination wins
only if it is processed before the deadline under the kernel lock. A received
message uses the same register layout as `SYS_RECV`. The timeout wait is
preemptible and uses the caller's hart timer; it does not reserve CPU time.

**REQ-SYS-013.** `SYS_SEND_TIMEOUT` applies the normal send capability and
peer checks and delivers the same payload. A positive duration has a checked
timer deadline; zero attempts an immediate rendezvous. An expired blocked send
returns `TIMED_OUT` without delivering the message. Matching, peer termination,
and expiry are serialized under the kernel lock.

**REQ-SYS-005.** `SYS_SYSINFO` locates authorization in the caller's own
kernel-resident CSpace; it does not accept a capability handle from the task.
The output range must fit wholly within the caller's private writable RAM.
`SystemInfo` is `#[repr(C)]` with fifteen consecutive `u64` words in this
order: `architecture` (32 or 64), `platform` (1 QEMU, 2 RP2350), `pmp_mode`
(1 TOR, 2 NAPOT with 32-byte minimum granularity), `timer_frequency_hz`,
`max_tasks`, `syscall_abi_version`, `shell_protocol_version`, `active_harts`
(the number of initialized `PerCpu` records registered with the scheduler),
`max_harts` (`MAX_HARTS`, currently 2), `tick_hz`, `total_ticks`,
`hart_total_ticks[MAX_HARTS]`, and `hart_idle_ticks[MAX_HARTS]`. The syscall
ABI version is 5 and the shell protocol version remains 4. `total_ticks` is
the platform's monotonic timer value; `timer_frequency_hz` converts it to
elapsed time since platform startup. `tick_hz` is the scheduler's regular
quantum rate, currently 100 Hz on both supported platforms. Each hart's total
counter counts regular scheduler quantum expirations since that hart joined
the scheduler; its idle counter is the subset whose hart had no running
user task. Early timer interrupts that only expire a sleep deadline do not
count as scheduler ticks. Counter values are monotonic and saturate at
`u64::MAX`. The copy may be unaligned and contains no pointers. The structure
remains a fixed-size ABI record; callers must use the reported ABI version
when interpreting its layout.

**REQ-SYS-006.** `CapSnapshot` is `#[repr(C)]` with four consecutive `u64`
fields: `slot`, `object_kind`, `target_id`, and `rights_mask`. Object kinds are
1 (`TaskEndpoint`), 2 (`Irq`), 3 (`SysInfo`), and 4 (`FaultTrigger`). The
target is the endpoint task ID, IRQ number, or fixed fault-task ID as
applicable; it is zero for `SysInfo`. Rights bits are `SEND=1`, `RECV=2`,
`IRQ_CLAIM=4`, `SYSINFO=8`, `GRANT=16`, and `REBOOT=32`. Snapshots expose no
kernel addresses or mutable CSpace storage.

**REQ-SYS-010.** `SYS_CAP_INFO` requires a `SysInfo` object carrying
`SYSINFO` in the caller's CSpace before inspecting the target, slot or
destination. The target must be in `0..MAX_TASKS` and refer to a populated
task slot; unpopulated slots return `NOT_FOUND`. Terminated tasks remain
populated and may be inspected. A CSpace slot in `0..MAX_CAPS_PER_TASK` that
contains `Empty` returns `ERR_INVALID_CAP`; an index outside that range or a
target ID outside `0..MAX_TASKS` returns `INVALID`. The fixed snapshot is
copied only to the caller's PMP-writable private memory.

**REQ-SYS-007.** `PmpRegionSnapshot` is `#[repr(C)]` with five consecutive
`u64` fields: `index`, `base_addr`, `size_bytes`, `mode`, and `permissions`.
Mode values are 1 (TOR) and 2 (NAPOT). Permission bits are read=1, write=2
and execute=4. Only configured user regions are reported; PMP register
encodings and kernel addresses are not.

## Shell command help

**REQ-SHELL-011.** `kestrel-sh` accepts `help` and `help <comando>`.
`help` without an argument retains its existing two-column command table,
including the description column at character 30. Detailed help is available
for `help`, `clear`, `ps`, `ticks`, `sleep`, `sysinfo`, `uptime`, `mon`,
`caps`, `pmp`, `grant`, `fault`, `led`, `i2c`, and `bootsel`. Each detailed
entry prints its exact usage, a concise description, and executable examples.
The descriptions identify relevant capabilities, task servers, and platform
behavior where applicable; help itself makes no syscall and grants no
authority. An unknown name prints `Comando desconocido` and suggests `help`.
Tab completion after the `help ` prefix uses the same command-name set.

**REQ-SYS-011.** `SYS_PMP_INFO` requires `SYSINFO` before inspecting the
target, requested entry or destination. The target must be in
`0..MAX_TASKS` and refer to a populated task slot; unpopulated slots return
`NOT_FOUND`, while terminated but populated tasks remain inspectable. The
index range is `0..MAX_PMP_REGIONS`,
where the platform's bound is in [the PMP contract](memory-pmp.md#pmp-introspection).
An out-of-range target or entry returns `INVALID`; inactive entries return
`NOT_FOUND`. The fixed snapshot is copied only to the caller's PMP-writable
private memory.

**REQ-SYS-008.** `SYS_BOOTSEL` is authorized by any caller CSpace capability
whose rights include `REBOOT` or `SYSINFO`, regardless of object kind.
`platform-qemu` returns `ERR_UNSUPPORTED`. `platform-rp2350` invokes the
ROM reboot service from M-mode with the BOOTSEL type, equivalent to the
RP2350 SDK's `reset_usb_boot` service; the operation is non-returning on
hardware.

## User-space GPIO IPC

**REQ-DRV-003.** GPIO is a user-space service, not a syscall. A client sends
one synchronous IPC request to its `gpio_server` endpoint with the operation
in `a1`: `1` (`SetHigh`), `2` (`SetLow`), `3` (`Toggle`) or `4` (`GetState`).
the remaining payload words are ignored. The server replies using the
sender-capability handle returned by `SYS_RECV` (local to `gpio_server`), with
status `a1 = 0` and state `a2 = 1` for high or `a2 = 0` for low. Unknown
operations receive `a1 = INVALID` and the current state in `a2`; the server
remains available.

The initial shell CSpace explicitly contains a `SEND|RECV` endpoint capability
to `gpio_server`, and the server's CSpace authorizes the shell to send requests
and receive replies. The periodic demonstration worker has a separate
`SEND|RECV` endpoint at the server; it may request only `Toggle` operations,
and the server replies through the worker's local sender handle. No U-mode
client may address the server using a task ID in place of a local capability
handle. QEMU and RP2350 implement the same message and reply protocol.

## User-space I2C bus IPC

**REQ-I2C-003.** I2C is a user-space service, not a syscall. Task 5,
`i2c_server`, receives IPC from the shell only when its CSpace authorizes the
sender capability with `SEND`. The shell holds a local `SEND` capability to
task 5; the server holds a local `SEND|RECV` endpoint to shell task 1.
Operation codes are fixed: `I2C_OP_PROBE = 1`, with address in `a2`, and
`I2C_OP_SCAN = 2`, with no additional request data. Probe replies have status
`a1 = 0` for ACK, `1` for NACK, `2` for controller timeout, `3` for
controller abort, or `INVALID` for a rejected address. Scan
replies pack the 16-byte address bitmap into the four native payload words
`a1..a4`, in little-endian byte order, with unused RV64 bytes zero. Bit `a % 8`
in byte `a / 8` represents address `a`. A scan error instead sets bit 0 of
`a1`, with error code in `a2` and failing address in `a3`; bit 0 cannot be set
in a successful scan because address zero is reserved. Only addresses `0x08..=0x77` are
probed; reserved addresses and unknown operations are rejected. QEMU's
deterministic server model ACKs only `0x3C` and `0x68`; RP2350 uses the
server-owned PMP MMIO mapping and bounded controller probes.

## User-space storage IPC

**REQ-STORAGE-003.** Task 6 accepts storage messages only from shell task 1.
The shell uses local endpoint handle 8 and the service uses handle 1. A request
is started with operation 1 (kind and byte length), followed by operation 2
chunks (packed bytes and chunk length), and operation 3 to execute. Operation
4 returns successive packed output chunks, with length zero at end. Operation
5 records a predefined shell event. Message and reply values are native IPC
words. The service validates operation, transaction state, length and
capacity and returns an explicit status; timed send/receive bounds each
rendezvous. Only the storage task accesses its private RAM.

## Error values in `a0`

**REQ-SYS-002.**
| Value | Name | When returned |
|---|---|---|
| `MAX` | `INVALID` | Endpoint names self or an absent task; IRQ is not owned or in flight; invalid sleep duration, introspection index, or output range. |
| `MAX - 1` | `PEER_GONE` | A specified peer is terminated, or a blocked IPC wait is woken due to peer termination; ordinary receive with `ANY` has no live authorized peer. |
| `MAX - 2` | `UNAVAILABLE` | A syscall numbered 4–8 or 10–17 is invoked outside an active scheduler. |
| `MAX - 3` | `CAP_SPACE_FULL` | A capability grant has no free destination slot. |
| `MAX - 4` | `NOT_FOUND` | `SYS_TASK_INFO`, `SYS_CAP_INFO`, or `SYS_PMP_INFO` names an unpopulated task slot; `SYS_PMP_INFO` names an inactive entry. |
| `MAX - 5` | `ERR_PERMISSION_DENIED` | A valid capability lacks a required right. |
| `MAX - 6` | `ERR_INVALID_CAP` | The handle is out of range, empty, or references the wrong object type; `SYS_CAP_INFO` names an empty slot. |
| `MAX - 7` | `ERR_UNSUPPORTED` | The selected platform does not implement the requested operation. |
| `MAX - 8` | `TIMED_OUT` | `SYS_RECV_TIMEOUT` reached its deadline without receiving a message. |

For `SYS_RECV_OR_NOTIFY`, `MAX` is the notification discriminator, not
`INVALID`; the mask is in `a1` (and `a2` for the RV32 high half). For this combined syscall, an invalid endpoint
or IRQ ownership uses `MAX - 3` to keep the notification discriminator
unambiguous; invalid capabilities still return `ERR_INVALID_CAP`. Error
returns do not define payload registers.
Notification masks and error values must be interpreted according to the
specific syscall.

## Task introspection

**REQ-SYS-004.** `SYS_TASK_INFO` is available only to tasks whose CSpace
contains the presented `SysInfo` capability with `SYSINFO`. The kernel checks authorization
before the index or output address. An index at least `MAX_TASKS` returns
`INVALID`; an unoccupied slot returns `NOT_FOUND`. Terminated tasks remain
occupied. A destination whose entire snapshot does not fit in the caller's
private writable task region, including arithmetic overflow, terminates the
caller as a store access violation with cause 7 and the destination as detail.
MMIO grants and other tasks' memory are never valid destinations. The copy
may be unaligned and exposes no kernel pointers or saved registers.

The `#[repr(C)]` snapshot consists of eight consecutive `u64` fields in this
order: `id`, `state`, `priority`, `ticks_used`, `wake_deadline_ticks`,
`pmp_region_count`, `hart_id`, and `run_ticks`. State is 0 Ready, 1 Running, 2
Blocked, or 3 Terminated. `hart_id` is 0 or 1 for a Running task and `MAX` for
every other state.
`ticks_used` counts scheduler quantum expirations while the task was running,
not elapsed hardware ticks or precise CPU time; it saturates at `u64::MAX`.
`run_ticks` is the cumulative number of regular scheduler quanta executed by
the task and is updated only when its owning hart's quantum expires; it also
saturates at `u64::MAX`. It is exposed separately so monitoring clients can
compute per-task deltas without interpreting budget accounting fields.
The deadline is zero when absent. The region count includes shared code,
private memory and an optional MMIO grant, excluding the catch-all deny entry.

**REQ-SYS-012.** The appended `SystemInfo` and `TaskSnapshot` counters are
fixed-width `u64` values on RV32 and RV64. `SYS_SYSINFO` and `SYS_TASK_INFO`
retain their existing `SYSINFO` authorization, private writable destination
validation, unaligned-copy behavior, and no-pointer disclosure rules. The
syscall ABI version changes whenever either record layout changes.

**REQ-SYS-003.** No syscall numbered 1 exists. Any unrecognized `a7` terminates the U-mode task
with `TaskResult { cause: MAX, detail: a7 }`. For a U-mode exception other
than access faults 1, 5, and 7, the result is
`TaskResult { cause: MAX, detail: mcause }`; access faults instead report
`cause: mcause, detail: mtval`. A kernel-mode unexpected trap panics.
