# Architecture

This specification describes the current implementation, not planned features.
See [memory and PMP](memory-pmp.md), [scheduler and IPC](scheduler-ipc.md), and
the [system-call ABI](syscalls.md) for the corresponding contracts.

## Execution and privilege

**REQ-ARCH-001.**
Kestrel is a bare-metal `#![no_std]`, `#![no_main]` microkernel with no external
crate dependencies or heap allocator. Kernel state, task slots, contexts, stacks,
and buffers use statically reserved or stack storage. `MAX_HARTS` is 2. Hart IDs
0 and 1 are supported and each has a statically allocated `PerCpu` record with
its current task index, a dedicated M-mode exception stack, and independent
tick/preemption counters. Unsupported hart IDs park in `wfi`.

The kernel executes in M-mode and owns traps, scheduling, PMP, the timer, the
PLIC, and diagnostic output. Tasks execute in U-mode, use `ecall` for kernel
services, and receive only the memory and optional MMIO grant configured for
them. User code is linked into the image; there is no process loader or
user-facing task-creation syscall. Trap entry uses the calling hart's dedicated
trusted kernel stack and restores the selected user context before `mret`.
Shared task/scheduler state is serialized by the `KernelLock` ticket spinlock
with RAII `SpinLockGuard`. Lock acquisition order is singular: there is one
kernel lock, nested acquisition is prohibited, and no guard may be held across
U-mode entry, `WFI`, or a context switch.

**REQ-SMP-001.**
`PerCpu` is indexed by `mhartid` in `0..MAX_HARTS`. Its `current_task` and
per-hart counters are local to the hart. A task may be selected only if it is
`Ready`; the transition to `Running` and assignment to a hart are atomic under
`KernelLock`. A task in `Running` state is owned by exactly one hart and can
never be assigned simultaneously to hart 0 and hart 1. Each hart has an
independent idle context and may idle while the other hart continues scheduling.

**REQ-SMP-002.**
On `platform-qemu`, hart 0 initializes shared kernel state before releasing hart
1 through the CLINT `MSIP` register. Hart 1 enters `_start_secondary` in M-mode,
establishes its own stack and `gp`, clears and acknowledges its software
interrupt, initializes its trap stack and PMP CSRs, then joins scheduling.
Hart 0 and hart 1 each program their own PMP context before returning to U-mode.
Each platform that supports two harts must release hart 1 only after shared
kernel state is ready and must initialize its independent per-hart state before
it joins scheduling.

**REQ-SMP-004.**
When a hart returns from U-mode to its idle scheduler loop and later selects a
task, it restores the task's complete saved context: `mepc` and all integer
registers, including its user stack pointer. This is equivalent to restoring a
task directly from a trap frame and permits a blocked or preempted task to
resume on either hart without restarting its entry point or losing register
state. Newly created tasks start with zeroed registers except for their
validated user stack pointer.

**REQ-SMP-005.**
`KernelLock` is a no-heap ticket spinlock implemented with atomics and guarded
by `SpinLockGuard` RAII. Lock acquisition order is singular: nested acquisition
is prohibited, and no guard is held while entering U-mode, waiting, or returning
through a context switch. The serving-ticket release uses Release ordering and
acquisition observes it with Acquire ordering; `try_lock` succeeds only when
there are no queued owners.

**REQ-SMP-006.**
`SystemInfo.active_harts` is the number of harts whose `PerCpu` state has been
initialized and registered with the scheduler; `max_harts` is `MAX_HARTS` (2).
The active count reflects successful startup, not platform capability. A
secondary-hart startup timeout leaves that hart inactive and must not prevent
the primary hart from scheduling.

The normal boot starts the IRQ-owning UART server, an interactive shell, a
fault demonstration task, `gpio_server`, a low-priority demonstration worker,
`i2c_server` and `storage_server` in U-mode. The shell has task-inspection,
UART, fault, GPIO, worker, I2C and storage endpoint capabilities but no MMIO
grant; it uses synchronous IPC for service requests. The servers and shell continue waiting for
input rather than shutting down after the banner. Kernel diagnostic output
still uses the platform's polling console.

**REQ-SHELL-001.** `kestrel-sh` displays `kestrel> `, accepts bounded lines
without heap allocation, echoes input and supports backspace, carriage return
and line feed. `help`, `ps`, `ticks`, `sleep <ms>`, `fault [mem|cap|spin]`,
`sysinfo`, `caps`, `pmp`, `uptime`, `mon [segundos]`, `bootsel`, `grant <slot> <target_task_id>
<rights>`, and the `led` commands are built in. `ps` uses only
`SYS_TASK_INFO`; it reports the owning hart for `Running` tasks and `-`
otherwise. `sysinfo` reports active and maximum harts. `ticks` and `sleep`
use the time syscalls. Malformed or overflowing numeric arguments are
rejected without invoking a syscall.

**REQ-SHELL-010.** `i2c scan` sends one bounded `I2C_OP_SCAN` request to the
dedicated `i2c_server` endpoint using its caller-local `SEND` capability. It
prints each discovered seven-bit address as two hexadecimal digits, or a clear
empty-bus message. The shell has no I2C MMIO mapping and does not access
controller registers. The command returns to the prompt after the server's
bounded scan completes.

**REQ-SHELL-012.** `bench ipc [N]` measures N synchronous shell/worker
request-reply exchanges, using hardware timer ticks and the frequency reported
by `SYS_SYSINFO`; it reports completed exchanges, elapsed microseconds, mean
round-trip microseconds and sequence errors. `stress smp [N]` makes the same
isolated tasks perform bounded CPU work and yields on each exchange, reports
per-task completed iterations, errors and timeouts, and samples the hart
assignments of both tasks in one locked snapshot. The test only reports success
when both tasks have been observed running simultaneously on different harts
and no errors or timeouts occurred. Both commands
default to 1000 and 2000 iterations respectively, accept 1..=5000, use bounded
IPC waits, retain the LED blink configuration (which may be delayed during
the command), and return to the prompt on errors. Hardware
execution and stack integrity cannot be inferred solely from QEMU results.

**REQ-SHELL-007.** On startup the shell prints the compact banner
`Kestrel Microkernel v0.1.0 | RISC-V SMP | PMP Isolation`. `help` presents a
two-column `COMANDO`/`DESCRIPCIÓN` table with a fixed 30-character command
column, grouped into Sistema, Seguridad y Capacidades, Pruebas de Fallo, and
Hardware. Every description starts at the same column, including
`pmp [task_id]`. The Hardware group includes `i2c scan`. `clear` emits the ANSI clear-screen and home sequence. The
prompt uses a subtle ANSI color; `ps` colors only the state label (`Running`
green, `Terminated` red) and preserves the exact text labels. The shell keeps
the last eight commands in a circular, fixed-size
history in its private zero-initialized BSS. Up/down escape sequences navigate
history, Tab completes a unique command or lists short matches, Ctrl+C cancels
the current line and prints a fresh prompt, and Ctrl+L clears the terminal
while preserving the current edit buffer. Line editing remains bounded and
uses no heap.

**REQ-SHELL-008.** `caps [task_id]` and `pmp [task_id]` query the shell itself
when no task ID is provided, or the specified populated task slot otherwise.
They use `SYS_CAP_INFO` and `SYS_PMP_INFO`; the kernel authorizes `SYSINFO`,
validates the target task and copies each fixed snapshot only to the caller's
own PMP-writable memory. Output does not expose kernel pointers or internal
CSpace storage.

**REQ-SHELL-009.** `uptime` prints elapsed time as `HH:MM:SS.mmm`, deriving
whole seconds and milliseconds from `SystemInfo.total_ticks` and
`timer_frequency_hz` with integer `u64` arithmetic and no floating point. It
also reports active-use percentages for both harts and their arithmetic mean.
`mon [segundos]` accepts 1 through 10 seconds, defaulting to 3. It takes
one-second samples using `SYS_SLEEP_MS` in 100 ms increments, prints per-hart
active and idle percentages plus per-task `run_ticks` deltas, and returns to
the prompt when `q` or Ctrl+C is received. During monitoring the shell keeps
no blocking UART reader pending: between sleeps it sends the UART server's
nonblocking one-byte poll request; other input bytes are ignored. A zero tick
delta reports 0% rather than dividing by zero. Both commands use only fixed
stack/BSS storage and the existing `SYSINFO`-authorized snapshots.

**REQ-SHELL-003.** `kestrel-sh` implements `led on`, `led off`, `led toggle`
and `led status` as synchronous IPC requests to `gpio_server`. `led blink
<ms>` accepts 50 through 5000 milliseconds and delegates periodic toggling to
the low-priority U-mode demonstration worker. While blinking, the worker uses
`SYS_RECV_TIMEOUT` with a 10 ms control-poll interval, sends GPIO toggles to
`gpio_server` through its dedicated endpoint, and accepts stop requests
without holding up shell input. The server authorizes the worker only for
`Toggle`; shell commands continue to use the shell's separate endpoint.
`led on`, `led off`, `led toggle`, and `led blink off` stop the active blink
before applying their requested state; `led blink off` leaves the LED off.
The shell has no direct GPIO/SIO MMIO mapping.

**REQ-SHELL-002.** `fault mem` activates the preconfigured isolated task by
IPC; `fault` without an argument remains an alias. That task attempts a store
outside its PMP region and is terminated by the kernel on the resulting
access fault. `fault cap` attempts `SYS_SEND` with a valid local endpoint
capability lacking `SEND` and reports `ERR_PERMISSION_DENIED`. `fault spin`
asks the low-priority U-mode demonstration worker to run a bounded,
CPU-intensive loop; the worker acknowledges before computing and timer
preemption lets the shell continue serving commands. The memory-fault
demonstration is one-shot because terminated task slots are not restarted.

## Capabilities

**REQ-CAP-001.** Each task has a kernel-resident static CSpace of nine slots.
A native-word `CapHandle` is an index in the calling task's CSpace, not an
object ID or a pointer. Slots contain an object (`TaskEndpoint(task ID)`,
`Irq(IRQ)`, `SysInfo`, `FaultTrigger`, or `Empty`) and rights (`SEND`, `RECV`,
`IRQ_CLAIM`, `SYSINFO`, `GRANT`, `REBOOT`). U-mode cannot write its CSpace. A handle
outside the table, an empty slot, or an object of the wrong kind is invalid;
a valid object without the required right is denied. Guessing a slot number
cannot manufacture authority not already installed in that caller's CSpace.
Handles are local indices, not cryptographic or globally unique tokens.

**REQ-CAP-002.** The M-mode boot configuration installs capabilities explicitly.
Normal task IDs are 0 for the UART server, 1 for the shell, 2 for the fault
task, 3 for `gpio_server`, 4 for the demonstration worker, 5 for
`i2c_server` and 6 for `storage_server`. In normal boot,
the shell has `SEND|RECV` for the UART server, a `RECV`-only endpoint to task 2
for the permission-fault demonstration, `SEND|RECV` for the singleton
`FaultTrigger` (task 2), a separate `SEND|RECV` endpoint to task 2 for
delegation, `SYSINFO|REBOOT`, and `SEND|RECV|GRANT` for `gpio_server` (task 3)
plus `SEND|RECV` for the worker (task 4), `SEND|RECV` for `i2c_server` (task
5), and `SEND|RECV` for `storage_server` (task 6).
The UART server has `SEND|RECV` for
the shell and `IRQ_CLAIM` for its owned UART IRQ. The fault task and
`gpio_server` have `RECV` for the shell; `gpio_server` and the worker have the
endpoint rights needed to receive and reply to their authorized peers. Only
the shell's GPIO endpoint has `GRANT`; only its `SysInfo` capability has
`REBOOT`. The singleton trigger does not create or restart tasks and cannot
address an arbitrary task slot. In normal boot, the UART server uses handle 1
for the shell and 4 for the IRQ; the shell uses handles 0 for UART, 1 for its
receive-only fault endpoint, 2 for `FaultTrigger`, 4 for the delegable fault
endpoint, 5 for `SysInfo`, 6 for `gpio_server`, 7 for the worker, and 8 for
storage. The
fault task and `gpio_server` use handle 1 for the shell; the worker uses handle
1 for the shell and 2 for `gpio_server`. These assignments are specific to
normal boot.

**REQ-CAP-003.** `SYS_CAP_GRANT` copies a capability only when its source has
`GRANT` and the caller also holds a `SEND` endpoint to the live destination
task. The new rights are exactly the bitwise intersection of the requested and
source rights. The kernel selects an empty destination slot; it never replaces
an occupied entry. No revocation, capability deletion, or delegation consent
protocol is provided. A recipient can be denied further slots by a task
holding `SEND` to it; granting does not alter PMP mappings
or IRQ ownership.

**REQ-SHELL-004.** `sysinfo`, `caps`, and `pmp` display system, capability,
and active PMP snapshots through the bounded introspection syscalls. `caps`
and `pmp` default to the shell's own task and accept an explicit populated
task ID. Output uses fixed columns and does not require heap allocation.
`bootsel` invokes the authorized reboot syscall; on QEMU it prints the
unsupported result and returns to the prompt.

**REQ-SHELL-005.** `grant <slot> <target_task_id> <rights>` parses a source
CSpace slot, destination task ID, and one or more `SEND`, `RECV`,
`IRQ_CLAIM`, `SYSINFO`, `GRANT`, or `REBOOT` rights separated by `|`. It
resolves a caller-local `TaskEndpoint` with `SEND` for the target and invokes
`SYS_CAP_GRANT`; the kernel requires `GRANT` on the source and attenuates
requested rights. It reports the returned destination slot or a clear error.
Malformed arguments and targets without a suitable local endpoint are rejected
without invoking the syscall.

**REQ-SHELL-006.** The low-priority U-mode demonstration worker shares no
mutable memory with the shell. It accepts shell control messages using
`SYS_RECV_TIMEOUT`, forwards GPIO operations through its own endpoint to
`gpio_server`, and uses bounded timer waits so stop commands are accepted
within one control-poll interval while blinking. Its `fault spin` workload is
finite and timer-preemptible.

## User-space GPIO driver

On RP2350, the GPIO server uses SIO `GPIO_OUT_SET` at offset `0x18`,
`GPIO_OUT_CLR` at `0x20`, and `GPIO_OUT_XOR` at `0x28`, writing only GP25's
bit. Its exclusive 64-byte NAPOT grant covers these aliases; the unavoidable
aligned window also contains output-enable registers. The shell receives no
GPIO MMIO grant.
M-mode sets `ACCESSCTRL.GPIO_NSMASK0[25]` while preserving the other GPIO
mask bits, so U-mode's Non-secure SIO writes can reach GP25.

**REQ-DRV-001.** Normal boot starts `gpio_server` as task 3 in U-mode. It
accepts synchronous IPC only from clients authorized by its CSpace. On
`platform-rp2350`, only this task receives the dedicated RW, non-executable
SIO GPIO register window needed to change GPIO output state. The shell, UART
server, fault task and other tasks receive no access to the GPIO/SIO registers.
Platform initialization configures the GP25 pad and selects the SIO function
before user tasks start; this mux configuration remains M-mode-only. The
server code changes only GP25's output bit.

**REQ-DRV-002.** The server implements the `SetHigh`, `SetLow`, `Toggle` and
`GetState` requests described in [the GPIO IPC ABI](syscalls.md#user-space-gpio-ipc).
`platform-qemu` uses the identical IPC protocol and an in-server simulated
state, initially off, so the complete user-mode service flow is testable
without granting GPIO MMIO.

## User-space I2C bus driver

**REQ-I2C-001.** Normal boot starts `i2c_server` as task 5 in U-mode with a
dedicated private stack/data slot. On RP2350, only this task receives a
read/write, non-executable NAPOT mapping of the aligned 4 KiB I2C0 block at
`0x40090000`; no other task, including `kestrel-sh`, receives this MMIO
mapping. M-mode releases I2C0 from reset and selects I2C0 on GP4 SDA and GP5
SCL with input and internal pull-up enabled, pull-down and output-disable
cleared. M-mode grants both cores secure
privileged and non-secure privileged/unprivileged access to I2C0 through
ACCESSCTRL, in addition to the task-specific PMP grant. Suitable external pull-ups are
still required for reliable physical operation. The server configures
Standard Mode and performs bounded single-byte read probes followed by STOP,
discarding the received byte without writing data to the device. Reads can
still have device-specific side effects. The server waits finitely for
controller enable/disable and transaction completion. An address NACK is
distinct from a timeout or other controller abort. The scan stops
and reports an error on timeout or controller abort; it does not report a wedged
bus as an empty one. Individual MMIO accesses and IPC scheduling must still
make progress. QEMU grants no I2C MMIO and the server
uses a deterministic model that ACKs only `0x3C` (SSD1306 reference) and
`0x68` (MPU-6050 reference).

**REQ-I2C-002.** The server accepts requests only from the shell endpoint
authorized by its CSpace. Fixed IPC operation `I2C_OP_PROBE` contains one
seven-bit address in `0x08..=0x77` and returns ACK/NACK; reserved addresses
are rejected. `I2C_OP_SCAN` probes that bounded range and returns a 16-byte
address bitmap. Address `a` is represented by bit `a % 8` in byte `a / 8`,
least-significant bit first. The bitmap is packed into the four native IPC
payload words in little-endian byte order; unused bytes on RV64 are zero.
A scan failure instead sets reserved address bit zero and includes an error
code and failing address; the shell emits a diagnostic after receiving it.
Unknown operations, invalid addresses and unauthorized senders are rejected
without accessing I2C hardware.

## User-space storage service

**REQ-STORAGE-001.** Task 6 owns a private 4096-byte RAM backend behind a
bounded `StorageBackend` byte interface and a private 2048-byte ring of 64
fixed-size log entries. Up to eight files have names of 1–15 ASCII letters,
digits, `_`, `-` or `.` and up to 512 bytes of content. The shell's bounded
command line imposes a smaller per-write limit. Storage is volatile and is
cleared on boot. A new complete log entry overwrites the oldest entry when
the ring is full; `dmesg` returns entries in chronological order. Boot, file
writes and execution of `bench ipc`, `stress smp` and `i2c scan` are logged.
The backend interface permits future implementations to report I/O errors; no
additional device or MMIO access is granted by this change.

**REQ-STORAGE-002.** `ls`, `cat <name>`, `write <name> <text>`, `rm <name>`
and `dmesg` use only bounded synchronous endpoint messages to the service.
Missing files, invalid names, full storage and IPC failures are reported
explicitly. `ls` includes each name and byte count. The shell never reads the
service's private memory. A successful write replaces the named file only
after validation. A snapshot read is serialized with all mutations by the
single storage task.

## Platform boundary

The user has reported successful Pico 2 boot, dual-hart scheduling and timer
accounting, interactive watchdog operation for over two minutes, GP25 LED
control, and a nonblocking I2C scan. These observations do not establish all
hardware behavior or validate subsequent changes.

**REQ-PLAT-001.** Cargo selects exactly one board: the default `platform-qemu`
or `platform-rp2350`, the latter requiring the RV32 target. The RP2350
implementation targets the Raspberry Pi Pico 2 Hazard3 core and uses an
RP2350 RISC-V boot image. QEMU remains the default and its existing behavior
is unchanged.

**REQ-PLAT-002.** The Pico 2 image is stored in XIP flash at `0x10000000` and
executes from main SRAM starting at `0x20000000`. Its boot block identifies a
RISC-V executable; startup initializes the RAM image before running the
kernel. The UART server uses UART0 PL011 at `0x40070000`. The 64-bit machine
timer is in the secure SIO at `0xd0000000`. UART0 uses physical interrupt 33;
notification masks retain physical IRQ numbers. Platform initialization
disables isolation on the GP25 pad in `PADS_BANK0`, selects SIO in
`IO_BANK0`, sets GP25 output low, and enables GP25 output in SIO.
Unsupported interrupt sources must be rejected.

**REQ-PLAT-003.** `make build-rp2350` builds an RV32 Pico 2 image and produces
a UF2 with the RP2350 RISC-V family identifier. `make check-rp2350`, Clippy and
the audit pipeline must build-check this platform. Compilation and model checking
are not evidence of physical-board behavior. The RP2350 boot ROM does not
provide secure boot for RISC-V; the BSP must not claim authenticated boot.
Hazard3 hardwires `mtval` to zero, so access-fault reports cannot identify the
faulting address on this board.
Hardware reference: [RP2350 datasheet](https://datasheets.raspberrypi.com/rp2350/rp2350-datasheet.pdf),
sections 3.8, 3.9 and 5.9.

**REQ-RP2350-001.**
After the primary hart has initialized shared scheduler state, the BSP starts
Hazard3 Core 1 through the SIO multicore FIFO (`FIFO_ST`, `FIFO_WR`, and
`FIFO_RD` at `0xd0000050..0xd000005c`). It sends the boot ROM sequence
`0, 0, 1, vector_table, sp_core1, entry_core1`; after every word it issues
`SEV` and waits for the matching FIFO echo. Before each zero word, it drains
the RX FIFO and issues `SEV`, matching the SDK's ROM resynchronization.
An incorrect echo restarts the sequence; retries are limited to 48 word exchanges.
FIFO polling and draining have deterministic finite bounds. Missing responses
or exhausted retries report the failed step and FIFO status. A failed handshake
leaves Core 1 inactive and does not block primary-hart scheduling indefinitely.
The handshake also has a shared 250 ms deadline measured by MTIME, alongside
the iteration bounds. Failure records identify the phase; successful startup
prints only `[SMP] core1 online`. These bounds assume MMIO accesses, interrupt
handlers, and polling UART diagnostic output themselves make progress.
The entry is `_start_secondary`.
Core 1 initializes its own stack, `gp`, `mscratch` exception stack, machine
timer comparator, interrupt enables, and NAPOT-32B PMP CSRs in M-mode before
registering its `PerCpu` state and joining the shared scheduler.

RP2350 launches the four-byte-aligned `_start_secondary`, first disabling
inherited interrupts and executing `fence.i`. Core 1 waits on a bounded RAM
handshake until Core 0 has received the final ROM FIFO echo, avoiding concurrent
secondary initialization during the ROM exchange. After initialization, Core 1
signals readiness and waits for Core 0 to release it into scheduling. Both
handshake waits are bounded.
Core 1 installs its per-hart quantum deadline while global interrupts are
disabled, then enables MTIE/MSIE and MIE. `MTIME` is shared; `MTIMECMP` and
its interrupt are core-local despite using the same SIO offsets on each hart.
Core 1 signals readiness after initializing its timer. Core 0 prints the online
record before releasing Core 1, which marks itself active and enters `run_hart`.
Core 1 joins via `run_secondary`; only Core 0 calls `run_smp` and initializes
the shared task set. RP2350 suppresses first-task UART records on both harts.
Successful completion enables both harts to schedule tasks.

**REQ-ARCH-002.**
`src/platform/mod.rs` selects `QemuVirt` or `Rp2350` as `Platform` and defines
the static `PlatformHal` interface:

| Interface | Contract |
|---|---|
| `UART_BASE`, `UART_IRQ`, `UART_SIZE` | UART address, interrupt source and MMIO window size for task configuration. |
| `early_init`, `debug_putc` | Early hardware initialization and polling diagnostic output. |
| `timer_now_ticks`, `timer_deadline_ticks`, `timer_set_next_ticks`, `timer_freq_hz` | Read time and comparator, program the next deadline, and report frequency; ticks and deadlines are `u64`. |
| `irq_init`, `irq_enable`, `irq_claim`, `irq_complete` | Initialize and control external interrupt sources, claim an optional source, and complete it. |
| `watchdog_init(timeout_ms)`, `watchdog_kick` | Arm the platform watchdog with a bounded timeout and reload it while the primary hart makes healthy scheduler progress. QEMU implements both as no-ops. |
| `watchdog_reboot` | Request a controlled platform reset; QEMU halts in `wfi`. |
| `shutdown_ok`, `shutdown_fail(NonZeroU8)` | Terminate successfully or with a nonzero failure code; neither returns. |

QEMU `virt` uses a 10 MHz CLINT, per-hart machine timer/software-interrupt
registers and PLIC machine contexts, NS16550A UART at `0x10000000` on IRQ 10,
and the `sifive_test` shutdown device. The
platform implementation contains the device addresses and device operations.
The board-specific linker, PMP and user UART implementations are selected with
the platform. A different board requires compatible architecture, memory
layout, PMP, and user-driver arrangements as well as a HAL.

**REQ-RP2350-003.**
The shared RP2350 machine timer is explicitly enabled with
`MTIME_CTRL.EN=1` and `FULLSPEED=1`, without debug-halt pauses. It runs directly
from the configured 12 MHz `clk_sys`; the reported timer frequency is therefore
12 MHz, independent of the unconfigured processor tick generators.
Each hart programs its core-local `MTIMECMP` before enabling `mie.MTIE`.
Both initial and saved-context U-mode entry set `mstatus.MPIE` before `mret`
on RP2350, ensuring `mstatus.MIE=1` in U-mode as required by RP2350-E7.

`platform-rp2350` configures the RP2350 watchdog in M-mode during early
initialization with a bounded 2000 ms timeout. The watchdog tick is derived
from the 12 MHz reference clock and runs at 1 MHz; the platform configures
watchdog reset selection to reset the chip while retaining the oscillators.
Hart 0 reloads the watchdog from its scheduler timer path and while idling, so
normal task execution and sleeping do not cause a reset. A stalled kernel or
disabled timer progress is recovered by the watchdog. `platform-qemu` provides
safe no-op initialization and kick operations. The watchdog remains enabled
during interactive scheduling. The primary hart reports WATCHDOG_REASON only
when it indicates a watchdog reset (bit 0: timer expiry, bit 1: software trigger).
An RP2350 panic disables the watchdog before emitting diagnostics.

**REQ-SAFETY-001.**
The M-mode panic handler emits
`[PANIC] hart=<id> mcause=<hex> mepc=<hex> mtval=<hex>` directly through the
platform's polling UART, without heap allocation, kernel locks, or scheduler
state. An atomic one-writer guard prevents two
harts from interleaving panic records; a second panicking hart halts without
writing. The handler also emits the Rust panic message and location, then remains
halted in `wfi` on both platforms.
The CSR values may be stale for a Rust assertion rather than a hardware trap.
UART hardware failure can still prevent a complete record.

## Native word width

**REQ-ARCH-003.**
The supported build targets are `riscv32imac-unknown-none-elf` and
`riscv64gc-unknown-none-elf`. General registers, saved `mepc`, task IDs,
addresses, IPC words, and syscall arguments and returns use `usize`: 32 bits
on RV32 and 64 bits on RV64. The trap frame has 32 native-width register slots;
entry and exit use `sw`/`lw` or `sd`/`ld` respectively. Kernel and task stack
entry points remain 16-byte aligned.

Notification masks are 64 bits. An owned IRQ must be in `1..64`; bit `irq`
denotes that source. Bit zero is not assignable. RV32 returns the low and high
halves in successive registers as defined in the syscall ABI. IPC carries four native words in
`a1..a4`. The UART WRITE protocol packs bytes little-endian in `a2` and accepts
1–4 bytes on RV32 or 1–8 on RV64. Values sent as native words are not a
fixed-width cross-architecture serialization format.

CLINT counters and deadlines remain `u64`. On RV32 the platform reads the
high, low, and high halves until the high values agree. QEMU programs the
comparator high half to `u32::MAX` before writing the low and final high
halves; RP2350 writes the low half to `u32::MAX`, then high and final low.
The RV32 build enables `zicsr` and `zifencei` in addition to the target's base
features.

## Deterministic time and CPU budgets

**REQ-TIME-001.**
`SYS_GET_TICKS` exposes the monotonic `PlatformHal::timer_now_ticks()` value
in raw platform ticks; it does not convert the counter to milliseconds. The
frequency is `PlatformHal::timer_freq_hz()`. RV64 returns the full `u64` in
`a0`; RV32 splits it into low/high words in `a0`/`a1`.
`SYS_SLEEP_MS` converts milliseconds to ticks with ceiling division, checks
the absolute-deadline addition for overflow, and blocks until the deadline.
The scheduler reprograms the existing timer comparator to the earliest of a
scheduler quantum or sleeping/budget-throttle deadline.

**REQ-TIME-002.** Each task may be assigned a `cpu_budget_ticks` limit. A task that consumes
that many scheduler quanta without voluntarily yielding is throttled until
the next quantum deadline, allowing other ready tasks to run; its usage
counter is then replenished. The budget is an optional kernel-side task
configuration, not a user syscall.

**REQ-TIME-005.** Each `PerCpu` record maintains monotonic, saturating
`total_ticks` and `idle_ticks` counters. A counter advances only when that
hart's regular scheduler quantum expires; `idle_ticks` advances only when
that hart has no `Running` user task. Timer interrupts that only service an
earlier sleep deadline do not advance either counter. Each task maintains a
monotonic, saturating `run_ticks` count, incremented on a regular quantum
expiration while that task is `Running` on its owning hart. The accounting
lock serializes updates and snapshots; no nested lock is acquired. The
reported scheduler `tick_hz` is
`timer_frequency_hz / scheduler_quantum_ticks` (100 Hz on QEMU and RP2350).
Clients calculate active percentage as
`100 * (delta_total - delta_idle) / delta_total` using integer arithmetic.
