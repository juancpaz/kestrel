# Memory layout and PMP

## Linked layout

**REQ-PLAT-004.** For the RP2350 port, the kernel and user image execute in SRAM. Each
task has a 16 KiB aligned private region, selected in one NAPOT entry; the
shared user code occupies a separate aligned 32 KiB NAPOT entry. Seven private
task regions are reserved: 12 KiB TOR regions on QEMU and 16 KiB NAPOT regions
on RP2350. RP2350 implements eight configurable PMP
entries with 32-byte minimum granularity and hardwired U-mode-permissive ROM,
peripheral and SIO entries. A lower-numbered dynamically configured catch-all
deny entry must override those defaults, except where an explicit user code,
private RAM or UART/GPIO/I2C MMIO grant has higher priority. The full UART register
window needed by the PL011 driver is granted exclusively to the server. The
aligned 64-byte SIO GPIO output window at `0xd0000000` is granted RW/NX only to
`gpio_server`; its code writes only GP25's bit in the set/clear/xor aliases.
The aligned 4 KiB `0x40090000` I2C0 block is granted RW/NX only to
`i2c_server`. The shell receives neither GPIO nor I2C MMIO.
`IO_BANK0` and `PADS_BANK0` are configured by M-mode platform initialization,
not mapped to U-mode.

The initial user demo uses task 0's private region as returned by the
platform's `pmp::task_range(0)`. Its data start and stack end must match that
region, and initialization clears only that region. On RP2350, kernel BSS
and kernel stacks separate user code from private user data; those sections
must not be cleared when preparing the user demo.

**REQ-PMP-001.**
`src/linker.ld` places the image at `0x80000000`. Boundaries below refer to
linker symbols, not fixed sizes for variable-length kernel sections.

| Order | Region | Contents |
|---|---|---|
| 1 | `_text_start` to `_text_end` | `.text.boot` and kernel `.text`, ending on a 4 KiB boundary. |
| 2 | `_rodata_start` to `_rodata_end` | Kernel read-only data, ending on a 4 KiB boundary. |
| 3 | `_data_start` to `_data_end` | Initialized kernel data, ending on a 4 KiB boundary. |
| 4 | `_bss_start` to `_bss_end` | `NOLOAD` zero-initialized kernel data, ending on a 4 KiB boundary. |
| 5 | `.stack` | Two dedicated 64 KiB M-mode stacks, one per supported hart, followed by alignment to `_kernel_end`. |
| 6 | `_user_start` to `_user_code_end` | Shared `.user.text`, exactly one aligned 32 KiB region including padding. |
| 7 | `_user_code_end` to `_user_tasks_end` | Seven consecutive private 12 KiB task data/stack regions, reserved as `NOLOAD`. `_user_end` is the end of slot 0. |

Boot clears kernel BSS; task creation clears its own entire 12 KiB region and
initializes its stack pointer to the region's end. User code entries must be
two-byte aligned and inside the shared code region. The shell's first 1 KiB of
private task memory is reserved for its zero-initialized fixed input/history
buffers; its stack grows down from the top of the same private region and must
not overlap that reservation.

**REQ-PMP-009.** Task 6 is the storage service. Its RAM backend, log ring,
metadata and stack reside exclusively within its own task region. It receives
no MMIO grant; the shell has no mapping of that region and accesses the service
only through its endpoint capability.

## Per-task PMP policy

**REQ-PMP-002.**
PMP entries are unlocked, so these U-mode restrictions do not constrain
M-mode. On QEMU the effective entries are configured in priority order:

| Entry | Address mode | U-mode permission |
|---|---|---|
| 0 | OFF | Lower bound for entry 1. |
| 1 | TOR | Shared user code region: read and execute, not write. |
| 2 | OFF | Lower bound for entry 3. |
| 3 | TOR | Current task's private 12 KiB region: read and write, not execute. |
| 4 | NAPOT or OFF | Optional current-task MMIO grant: read and write, not execute. |
| 5 | NAPOT | Catch-all deny. |

This enforces W^X for the mapped user code, private data/stack, and granted
MMIO. Other tasks' private regions and kernel memory are not accessible to
U-mode. Addresses in `pmpaddr` are encoded with the architectural `>> 2`;
RV64 configures these entries through `pmpcfg0`, and RV32 through `pmpcfg0`
and `pmpcfg1`. RP2350 instead uses NAPOT entries 0, 1 and 2 for code, private RAM and one
optional UART, GPIO or I2C MMIO grant, followed by catch-all deny in entry 3.
RP2350-E6 swaps the read and execute permission bits: RW/NX therefore uses
configuration byte `0x1e`, while RX remains `0x1d`. NAPOT encodings retain
their low two one bits for the 32-byte granule. CSR verification normalizes
those two bits in active NAPOT address readback, because the RP2350-era
Hazard3 read path clears them even though the internal match address retains
them. All remaining address bits and the full configuration must match exactly.

**REQ-SMP-003.**
PMP CSRs are hart-local. Before either hart enters or resumes a U-mode task,
that hart installs and verifies the task's private region and optional MMIO
grant in its own PMP registers. Shared code bounds may be identical, but a
private task mapping is never inferred from the other hart's PMP state. A
context switch may not return to U-mode until the current hart's PMP state
matches its exclusively assigned `Running` task.

**REQ-RP2350-002.**
Hazard3 Core 1 initializes its own NAPOT-32B PMP entries in M-mode before
joining scheduling. Each hart programs its own PMP CSRs on every task switch;
the shared code, private task RAM, optional MMIO grant, and catch-all deny
layout are independently installed and verified on that hart.

**REQ-PMP-003.** At scheduler setup, an MMIO grant must have a power-of-two
size, be aligned to its size, not overflow, and not overlap another task's
grant. A task has at most one grant. QEMU requires at least eight bytes and an
end at or below `_text_start`; RP2350 permits only the 128-byte UART0 window,
the aligned 64-byte SIO GPIO output window, or the aligned 4 KiB I2C0 window.
The GPIO window is exclusive to task 3 (`gpio_server`), and the I2C0 window
is exclusive to task 5 (`i2c_server`); no other task receives those mappings.

**REQ-PMP-007.** The sixth private task slot belongs to `i2c_server` (task 5).
On RP2350, only this task may receive `MmioRegion::I2C`, exactly the aligned
4 KiB range `0x40090000..0x40091000`; `kestrel-sh` (task 1) and every other
task receive no mapping for this range. The kernel validates the region's
alignment, size and exclusive owner before installing the existing optional
NAPOT MMIO entry. On QEMU the server's I2C model needs no MMIO mapping.
On activation the kernel disables the old MMIO grant, replaces the
private-region bounds and MMIO address, installs the new permissions, and
checks the resulting PMP registers. Thus a grant is accessible only while its
owner's context is active. The QEMU UART grant is eight bytes at
`Platform::UART_BASE`.

## Violations

**REQ-PMP-004.**
For U-mode access faults, `mcause` 1 (instruction access fault), 5 (load
access fault), and 7 (store/AMO access fault) terminate the task and record
`TaskResult { cause: mcause, detail: mtval }`. The kernel logs the violation
and schedules another task where applicable. These are access-fault outcomes,
not a promise that every invalid instruction or alignment fault has one of
these three codes. Other U-mode exceptions use the generic exception result
described in [syscalls.md](syscalls.md).

## PMP introspection

**REQ-PMP-005.** `SYS_PMP_INFO` reports the platform-configured entry layout
for the caller without exposing PMP CSRs or kernel pointers. The QEMU layout
has six entries (indices 0–5): entries 1 and 3 are active TOR code and private
RAM, entry 4 is active NAPOT MMIO only when a grant exists, and entry 5 is the
active NAPOT deny region; entries 0 and 2 are inactive lower-bound entries.
The RP2350 layout has four entries (indices 0–3): entry 0 is active NAPOT
shared code, entry 1 active NAPOT private RAM, entry 2 active NAPOT MMIO only
when granted, and entry 3 active NAPOT deny. `MAX_PMP_REGIONS` is therefore
6 on QEMU and 4 on RP2350. Reported permissions are the effective user
permissions: code is RX, private RAM and granted MMIO are RW, and catch-all
deny is none. QEMU TOR ranges reflect the configured boundary pairs; the
deny entry covers the platform's encoded physical address range.

**REQ-PMP-006.** The enlarged fixed `SystemInfo` (120 bytes) and
`TaskSnapshot` (64 bytes) remain output records, not user-controlled
addresses. Their syscalls validate that the entire destination lies in the
caller's private writable PMP region before copying. The `kestrel-sh` uptime
and monitor scratch records remain on its private stack/BSS; no PMP entry,
shared-code region, task-memory size, or U-mode permission is enlarged for
telemetry.

**REQ-PMP-008.** `kestrel-sh` command-help text is immutable and is not copied
into task-private buffers or allocated from a heap. The live U-mode strings
reside in the shared `.user.text` image covered by the 32 KiB RX
shared-code PMP entry; they therefore consume only the image's existing
shared-region capacity, not private task RAM. On RP2350 the selected linker
layout copies that shared image into SRAM before execution. It does not place
the strings in Flash XIP `.rodata`: ordinary `.rodata` is part of the kernel
RAM image and is not accessible to U-mode under the current PMP policy. Any
future move of these strings to Flash XIP must first define and verify an
explicit read-only U-mode PMP mapping; do not broaden access to kernel
`.rodata` or silently enlarge the current shared-code entry.

## RP2350 watchdog register access

**REQ-PLAT-005.** The RP2350 watchdog and tick-generator registers are
M-mode-only platform controls and are never granted to U-mode tasks:

| Register | Address | Purpose |
|---|---:|---|
| `WATCHDOG_CTRL` | `0x400d8000` | Enable or trigger watchdog reset. |
| `WATCHDOG_LOAD` | `0x400d8004` | Set/reload the bounded timeout in 1 MHz ticks. |
| `TICKS_WATCHDOG_CTRL` | `0x40108030` | Enable the dedicated watchdog tick generator. |
| `TICKS_WATCHDOG_CYCLES` | `0x40108034` | Set 12 reference-clock cycles per 1 MHz tick. |
| `PSM_WDSEL` | `0x40018008` | Select resettable blocks, preserving ROSC and XOSC. |

Initialization disables the watchdog while programming the tick source,
reset selection, and load value, then enables it. A 2000 ms timeout fits the
24-bit load counter. Kicks reload the configured timeout during interactive
scheduling; U-mode receives no watchdog access. Panic disables
the watchdog before printing and halts instead of requesting a software-triggered
reset.
