# Architecture

This specification describes the current implementation, not planned features.
See [memory and PMP](memory-pmp.md), [scheduler and IPC](scheduler-ipc.md), and
the [system-call ABI](syscalls.md) for the corresponding contracts.

## Execution and privilege

**REQ-ARCH-001.**
Kestrel is a bare-metal `#![no_std]`, `#![no_main]` microkernel with no external
crate dependencies or heap allocator. Kernel state, task slots, contexts, stacks,
and buffers use statically reserved or stack storage. Only hart 0 runs the
kernel; other harts park in `wfi`.

The kernel executes in M-mode and owns traps, scheduling, PMP, the timer, the
PLIC, and diagnostic output. Tasks execute in U-mode, use `ecall` for kernel
services, and receive only the memory and optional MMIO grant configured for
them. User code is linked into the image; there is no process loader or
user-facing task-creation syscall. Trap entry saves the general registers on a
trusted kernel stack and restores the selected user context before `mret`.

The normal boot starts the IRQ-owning UART server, an interactive shell and a
fault demonstration task in U-mode. The shell has the task-inspection
capability but no MMIO grant; it uses synchronous IPC for UART input and
output. The server and shell continue waiting for input rather than shutting
down after the banner. Kernel diagnostic output still uses the platform's
polling console.

**REQ-SHELL-001.** `kestrel-sh` displays `kestrel> `, accepts bounded lines
without heap allocation, echoes input and supports backspace, carriage return
and line feed. `help`, `ps`, `ticks`, `sleep <ms>` and `fault` are built in.
`ps` uses only `SYS_TASK_INFO`; `ticks` and `sleep` use the time syscalls.
Malformed or overflowing sleep arguments are rejected without sleeping.

**REQ-SHELL-002.** `fault` activates a preconfigured isolated task by IPC.
That task attempts a store outside its PMP region and is terminated by the
kernel on the resulting access fault. The shell remains operational and
reports its terminated state via introspection. The demonstration is one-shot:
the existing scheduler does not restart terminated task slots, and subsequent
`fault` commands report that the demonstration has already terminated.

## Platform boundary

**REQ-ARCH-002.**
`src/platform/mod.rs` selects `QemuVirt` as `Platform` and defines the static
`PlatformHal` interface:

| Interface | Contract |
|---|---|
| `UART_BASE`, `UART_IRQ` | UART address and interrupt source for task configuration. |
| `early_init`, `debug_putc` | Early hardware initialization and polling diagnostic output. |
| `timer_now_ticks`, `timer_deadline_ticks`, `timer_set_next_ticks`, `timer_freq_hz` | Read time and comparator, program the next deadline, and report frequency; ticks and deadlines are `u64`. |
| `irq_init`, `irq_enable`, `irq_claim`, `irq_complete` | Initialize and control external interrupt sources, claim an optional source, and complete it. |
| `shutdown_ok`, `shutdown_fail(NonZeroU8)` | Terminate successfully or with a nonzero failure code; neither returns. |

QEMU `virt` uses a 10 MHz CLINT, PLIC machine context for hart 0, NS16550A
UART at `0x10000000` on IRQ 10, and the `sifive_test` shutdown device. The
platform implementation contains the device addresses and device operations.
The boundary is not a complete board port: the linker script still fixes RAM
at `0x80000000`, and the user UART server assumes NS16550A registers and an
eight-byte MMIO region. A different board requires compatible architecture,
memory layout, PMP, and user-driver arrangements as well as a HAL.

## Native word width

**REQ-ARCH-003.**
The supported build targets are `riscv32imac-unknown-none-elf` and
`riscv64gc-unknown-none-elf`. General registers, saved `mepc`, task IDs,
addresses, IPC words, and syscall arguments and returns use `usize`: 32 bits
on RV32 and 64 bits on RV64. The trap frame has 32 native-width register slots;
entry and exit use `sw`/`lw` or `sd`/`ld` respectively. Kernel and task stack
entry points remain 16-byte aligned.

Notification masks are one native word. An owned IRQ must be in
`1..usize::BITS`: 1–31 on RV32 or 1–63 on RV64; bit `irq` denotes that
source. Bit zero is not assignable. IPC carries four native words in
`a1..a4`. The UART WRITE protocol packs bytes little-endian in `a2` and accepts
1–4 bytes on RV32 or 1–8 on RV64. Values sent as native words are not a
fixed-width cross-architecture serialization format.

CLINT counters and deadlines remain `u64`. On RV32 the platform reads the
high, low, and high halves until the high values agree, and programs the
comparator high half to `u32::MAX` before writing low and final high halves.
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
