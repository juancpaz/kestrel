# Kestrel

Kestrel is a small RISC-V bare-metal microkernel for QEMU `virt` and an
experimental Raspberry Pi Pico 2 (RP2350 Hazard3) build. It is
`no_std`, has no heap allocator or external crate dependencies, and runs its
kernel in M-mode and linked tasks in U-mode. PMP separates task memory and
enforces W^X; a timer supports preemption, sleeping and optional quantum-based
CPU budgets. Kernel-owned per-task capability spaces authorize IPC,
notifications, introspection and attenuated delegation. `PlatformHal`
isolates the platform device operations, with board-specific linker, PMP and
UART implementations. RV64 and RV32 are supported build targets. The RP2350
image has not been validated on physical hardware.

```text
  U-mode   +----------------+  IPC / notifications  +----------------+
           | User task      | <--------------------> | UART server    |
           | private RW     |                       | private RW/MMIO|
           +-------+--------+                       +-------+--------+
                   | ecall / traps                          |
  ================ PMP and privilege boundary ========================
  M-mode   +---------------------------------------------------------+
           | Scheduler | IPC | trap handling | PMP | timer / PLIC   |
           +-----------------------------+---------------------------+
                                         | PlatformHal
           +-----------------------------v---------------------------+
           | QEMU virt or RP2350: timer, IRQ controller and UART     |
           +---------------------------------------------------------+
```

The [architecture specifications](specs/architecture.md),
[traceability matrix](specs/traceability.md), and
[safety manual](docs/safety-manual.md) state the implemented contracts,
evidence and limitations. The project is not certified.

## Interactive shell

`make run` starts `kestrel-sh` on the QEMU console. Enter `help`, `ps`,
`ticks`, `sleep <ms>`, or `fault`. The fault demonstration is one-shot and
terminates an isolated task; the shell remains available. Tick values are
hexadecimal; the `ps` counter records scheduler quanta, not precise CPU time.
Use QEMU's `Ctrl-A`, then `X`, to exit.
The experimental RP2350 image uses UART0 on GPIO0 (TX) and GPIO1 (RX) at
115200 baud, 8N1; it does not provide a USB console.

## Verification

Install Rust via rustup, QEMU's RISC-V system emulators, GNU Make, Python 3 and
[Kani](https://model-checking.github.io/kani/install-guide.html). Rustup uses
the toolchain, components and targets pinned in `rust-toolchain.toml`; Kani
manages its own verification toolchain.

| Command | Purpose |
|---|---|
| `make test` | Run the RV64 custom integration suite and interactive UART shell test in QEMU, with three-second emulator timeouts. |
| `make run` | Run the RV64 demonstration in QEMU. For automated use, run `timeout 3s make run`. |
| `make check-rv32` | Compile for RV32; this is not an RV32 execution test. |
| `make build-rp2350` / `make check-rp2350` | Build the Pico 2 RV32 ELF and `target/kestrel-rp2350.uf2`; physical boot is not tested. |
| `make lint` | Run Clippy on QEMU RV64/RV32 test builds and the RP2350 build, with warnings denied. |
| `make verify` | Run the Kani bounded model-checking harnesses on the host model. |
| `make audit` | Run formatting, lint, integration, RV32 and RP2350 builds, UF2 tests and Kani checks; write the evidence report only on success. |

QEMU tests cover selected examples; Kani checks only the properties and
assumptions of its harnesses. Neither replaces testing on target hardware or an
independent certification assessment.
