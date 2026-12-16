**English** | [Español](README.es.md)

# Kestrel

High-integrity `no_std` RISC-V SMP microkernel with capability-based access
control, hardware PMP isolation, and bounded formal verification.

`Rust no_std` · `RISC-V RV64 & RV32 / RP2350` · `MILS-inspired architecture` ·
`Kani formal verification` · `Zero heap` · `MIT OR Apache-2.0`

Kestrel is a bare-metal RISC-V microkernel in Rust with isolated user-mode
services. It runs on QEMU `virt` (`RV64GC`, two harts) and has an experimental
Raspberry Pi Pico 2 / RP2350 Hazard3 (`RV32IMAC`, dual-core) port. The kernel
and services are `no_std`, use no heap allocator and have no external crate
dependencies.

> **Hardware status:** RP2350 is cross-compiled and packaged, but has not been
> validated on a physical board. QEMU and model checking do not establish
> hardware behavior or constitute a security certification.

## Architectural Overview & Threat Model

Kestrel follows a MILS-inspired separation: a small M-mode kernel schedules
U-mode tasks and controls their PMP mappings and capabilities. The shell
reaches devices through isolated servers, not direct MMIO. The design assumes
that a user task may be faulty or unauthorized; the kernel and its boot
configuration remain trusted. Physical attacks, compromised M-mode code and
unmodeled hardware behavior are outside the demonstrated guarantees.

Following Kerckhoffs's principle, the design and security mechanisms are
open: protection relies on configured hardware isolation and checked
capabilities, not on concealing their implementation. Formal checks cover
specific bounded models, not the whole system.

![Kestrel MILS Architecture](docs/architecture.svg)

## Key Features

### Hardware Memory Isolation (`RISC-V PMP`)

Each task has a private read/write, non-executable stack/data region and
shares a 16 KiB read/execute, non-writable user-code region. A context switch
installs the selected task's PMP configuration on the current hart. QEMU uses
TOR for code and task memory; RP2350 uses aligned NAPOT entries with 32-byte
minimum granularity. A cross-task access triggers an access fault and
terminates the offending task.

![Kestrel PMP Memory Isolation](docs/memory-pmp.svg)

On RP2350, only the appropriate server receives each UART0, GPIO/SIO or I2C0
MMIO grant; the shell has none. QEMU simulates GPIO and I2C, with I2C ACKs at
`0x3C` and `0x68`. On RP2350, the shared image, including user code and static
shell text, currently executes from SRAM; it is not mapped from Flash XIP.
See [memory and PMP](specs/memory-pmp.md).

### Capability-Based Security (`CSpace`) & IPC

Each task has a kernel-resident CSpace; a handle is a local slot index, not a
pointer. The kernel checks the object and rights before a synchronous
`SYS_SEND`/`SYS_RECV` rendezvous. Replies are separate sends, not implicit
`SYS_CALL` replies. `fault cap` demonstrates denial of a valid endpoint
without `SEND`.

![Kestrel CSpace and IPC Flow](docs/ipc-cspace.svg)

`grant` requires `GRANT` on the source capability and a `SEND` endpoint to
the target. The transferred rights are the intersection of requested and
source rights; a grant does not change PMP mappings. Current rights include
`SEND`, `RECV`, `IRQ_CLAIM`, `SYSINFO`, `GRANT` and `REBOOT`. There is no
capability revocation or deletion interface. See
[scheduler and IPC](specs/scheduler-ipc.md) and [syscalls](specs/syscalls.md).

- **Dual-hart SMP:** QEMU starts with `-smp 2`; RP2350 uses a bounded SIO FIFO
  boot handshake for the second Hazard3 core.
- **Static footprint:** `no_std`, no heap, fixed task slots and buffers; a
  ticket spinlock with an RAII guard serializes shared kernel state.
- **Diagnostics:** RP2350 watchdog support and a lock-free UART panic dump
  with hart ID, `mcause`, `mepc` and `mtval`; QEMU's watchdog is a no-op.
  Physical watchdog and reset behavior remain unverified.
- **Verification:** 11 bounded [Kani](https://model-checking.github.io/kani/)
  harnesses model CSpace rejection and attenuation, NAPOT/TOR encoding and
  region isolation, scheduler selection and single-hart ownership, timeout
  wakeups, ticket-lock behavior, snapshot destination bounds and IPC
  peer-termination wakeups. Snapshot bounds are not a proof of all IPC
  buffers. Kani treats atomics sequentially and does not model concurrent
  hart interleavings. `make audit` records tool caveats in
  `target/audit-report.md`.
- **Evidence:** bidirectional requirements mapping in
  [traceability](specs/traceability.md) and the `unsafe` inventory in the
  [safety manual](docs/safety-manual.md).

## Interactive Shell (`kestrel-sh`) & Live Demo

The shell displays Spanish messages on both language editions of this
documentation. `help [command]` shows the command table or detailed help.

| Command | Purpose |
|---|---|
| `help [command]` | General or command-specific help. |
| `clear` | Clear the terminal. |
| `ps` | Task state, hart and accumulated ticks. |
| `ticks` | Read the monotonic timer. |
| `sleep <ms>` | Sleep without stopping other tasks. |
| `sysinfo` | Platform, PMP, timer and hart information. |
| `uptime` | Elapsed time and average hart load. |
| `mon [seconds]` | Per-hart and task load, 1–10 seconds; default 3. |
| `caps [id]` | Inspect a task's capability slots. |
| `pmp [id]` | Inspect a task's PMP regions. |
| `grant <slot> <task> <rights>` | Delegate attenuated rights. |
| `fault [mem\|cap\|spin]` | Demonstrate a memory fault, denied capability or preemption. |
| `led on\|off\|toggle\|status\|blink <ms>\|blink off` | Control the GPIO server and blink worker. |
| `i2c scan` | Scan through the I2C server. |
| `bootsel` | Request USB bootloader mode; unsupported on QEMU. |

Use ↑/↓ for the eight-command history, `Tab` for completion, `Ctrl+C` to
cancel the current line and `Ctrl+L` to clear while preserving it. `Tab` also
completes command names after `help `. `mon` accepts `q` or `Ctrl+C` to stop
monitoring.

Example commands in a QEMU shell:

```text
SMP hart 0 running task ...
SMP hart 1 running task ...
kestrel> sysinfo
  [architecture, platform, PMP, timer and active harts]
kestrel> uptime
  [elapsed time and average hart load]
kestrel> mon 3
  [three per-hart and task samples]
kestrel> fault cap
fault cap: ERR_PERMISSION_DENIED
kestrel> fault mem
  [the isolated fault task is terminated by a PMP access fault]
kestrel> fault spin
fault spin started
kestrel> mon 3
  [per-hart and task samples]
kestrel> led blink 250
LED blink started
kestrel> led off
kestrel> i2c scan
I2C scan
ADDRESS
0x3C
0x68
```

Ellipses and bracketed lines describe variable output, not literal shell
output; scheduling output order can vary. The fault
task is one-shot until reboot. The spin workload is finite and may finish
before monitoring begins; LED blinking uses a low-priority worker and leaves
the prompt responsive. Blink intervals are 50–5000 ms.

## Quick Start (QEMU & Raspberry Pi Pico 2 / RP2350)

Install GNU Make, Python 3, QEMU with `qemu-system-riscv64`, and Rust via
rustup. `rust-toolchain.toml` pins the nightly toolchain, components and the
`riscv64gc-unknown-none-elf` and `riscv32imac-unknown-none-elf` targets.
Kani is optional for ordinary QEMU use; `make audit` requires Kani 0.68.0 and its supported
toolchain; see the [Kani installation guide](https://model-checking.github.io/kani/install-guide.html).

```sh
make run            # interactive QEMU console; Ctrl-A then X exits
make test           # kernel and interactive shell integration tests
make build-rp2350   # target/kestrel-rp2350.uf2
make audit          # format, lint, tests, builds, UF2 checks and Kani
```

Automated QEMU runs must be bounded, for example `timeout 3s make run`.
`make audit` writes `target/audit-report.md` after its gates succeed.

For Pico 2, connect a **3.3 V logic-level** UART adapter at 115200 baud, 8N1:

| Pico 2 / Pico 2 H pin | 3.3 V UART adapter |
|---|---|
| GP0 / UART0 TX | RXD |
| GP1 / UART0 RX | TXD |
| GND | GND |

Hold **BOOTSEL** while connecting the board by USB, then copy
`target/kestrel-rp2350.uf2` to the exposed USB mass-storage volume. The
`bootsel` shell command requests the ROM bootloader on RP2350, but its physical
behavior is not yet validated. For a real I2C bus, GP4 is SDA and GP5 is SCL;
use suitable external pull-ups.

## Repository Layout & License

```text
src/                 Kernel, platforms and U-mode services
specs/               Contracts: architecture.md, memory-pmp.md,
                     syscalls.md and traceability.md
docs/                safety-manual.md and the three SVG diagrams
scripts/             Integration tests, audit and UF2 tooling
Makefile             Build, run and verification targets
```

Licensed under **MIT OR Apache-2.0**, at your option: [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE). See also [LICENSE](LICENSE).
