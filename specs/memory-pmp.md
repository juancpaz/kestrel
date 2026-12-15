# Memory layout and PMP

## Linked layout

**REQ-PMP-001.**
`src/linker.ld` places the image at `0x80000000`. Boundaries below refer to
linker symbols, not fixed sizes for variable-length kernel sections.

| Order | Region | Contents |
|---|---|---|
| 1 | `_text_start` to `_text_end` | `.text.boot` and kernel `.text`, ending on a 4 KiB boundary. |
| 2 | `_rodata_start` to `_rodata_end` | Kernel read-only data, ending on a 4 KiB boundary. |
| 3 | `_data_start` to `_data_end` | Initialized kernel data, ending on a 4 KiB boundary. |
| 4 | `_bss_start` to `_bss_end` | `NOLOAD` zero-initialized kernel data, ending on a 4 KiB boundary. |
| 5 | `.stack` | 64 KiB kernel stack, followed by alignment to `_kernel_end`. |
| 6 | `_user_start` to `_user_code_end` | Shared `.user.text`, exactly one 4 KiB page including padding. |
| 7 | `_user_code_end` to `_user_tasks_end` | Four consecutive private 12 KiB task data/stack regions, reserved as `NOLOAD`. `_user_end` is the end of slot 0. |

Boot clears kernel BSS; task creation clears its own entire 12 KiB region and
initializes its stack pointer to the region's end. User code entries must be
two-byte aligned and inside the shared code page.

## Per-task PMP policy

**REQ-PMP-002.**
PMP entries are unlocked, so these U-mode restrictions do not constrain
M-mode. The effective entries are configured in priority order:

| Entry | Address mode | U-mode permission |
|---|---|---|
| 0 | OFF | Lower bound for entry 1. |
| 1 | TOR | Shared user code page: read and execute, not write. |
| 2 | OFF | Lower bound for entry 3. |
| 3 | TOR | Current task's private 12 KiB region: read and write, not execute. |
| 4 | NAPOT or OFF | Optional current-task MMIO grant: read and write, not execute. |
| 5 | NAPOT | Catch-all deny. |

This enforces W^X for the mapped user code, private data/stack, and granted
MMIO. Other tasks' private regions and kernel memory are not accessible to
U-mode. Addresses in `pmpaddr` are encoded with the architectural `>> 2`;
RV64 configures these entries through `pmpcfg0`, and RV32 through `pmpcfg0`
and `pmpcfg1`.

**REQ-PMP-003.** At scheduler setup, an MMIO grant must have a power-of-two size of at least
eight bytes, be aligned to its size, not overflow, end at or below
`_text_start`, and not overlap another task's grant. A task has at most one
grant. On activation the kernel disables the old MMIO grant, replaces the
private-region bounds and MMIO address, installs the new permissions, and
checks the resulting PMP registers. Thus a grant is accessible only while its
owner's context is active. The UART grant is eight bytes at `Platform::UART_BASE`.

## Violations

**REQ-PMP-004.**
For U-mode access faults, `mcause` 1 (instruction access fault), 5 (load
access fault), and 7 (store/AMO access fault) terminate the task and record
`TaskResult { cause: mcause, detail: mtval }`. The kernel logs the violation
and schedules another task where applicable. These are access-fault outcomes,
not a promise that every invalid instruction or alignment fault has one of
these three codes. Other U-mode exceptions use the generic exception result
described in [syscalls.md](syscalls.md).
