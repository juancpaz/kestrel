# Kestrel

Kestrel is a bare-metal RISC-V microkernel written in Rust. It targets
`RV64GC` and `RV32IMAC`, runs on QEMU `virt`, and includes an experimental
RP2350 (Raspberry Pi Pico 2) Hazard3 port. The kernel and user services use
`#![no_std]`, contain no heap allocator, and have no external crate
dependencies.

## Architecture

```text
U-mode
+----------------------+    ecall / IPC / notifications
| kestrel-sh           |<--------------------------------+
| uart                |                                  |
| gpio_server         |                                  |
+----------+-----------+                                  |
           | PMP-isolated private memory                 |
===========|==============================================|====
M-mode     |                                              |
+----------v----------------------------------------------+--+
| Scheduler | CSpace | trap/PMP control | IPC | timer/PLIC   |
+--------------------------+-------------------------------+
                           | PlatformHal
           +---------------+---------------+
           | QEMU virt      | RP2350      |
           +-------------------------------+
```

### Security

- **PMP spatial isolation:** QEMU uses `TOR`; RP2350 uses `NAPOT-32B`. Task
  regions are private, writeable memory is separate from executable memory,
  and kernel addresses are not exposed through diagnostic snapshots.
- **Capability access control:** a seL4-style `CSpace` attenuates IPC,
  notification, reboot and `SYSINFO` rights. Empty slots and unauthorized
  callers are rejected explicitly.
- **Temporal determinism:** tasks have `SYS_SLEEP_MS` support and an enforced
  CPU-budget quantum; preemption and timer behavior remain platform-owned.
- **Panic-free kernel interfaces:** ABI paths validate PMP ranges, capability
  rights and platform support before copying data or performing device calls.
- **Formal verification:** Kani model-checking harnesses verify bounded
  scheduler and memory-relevant properties. QEMU tests and host builds cover
  the implementation; neither replaces target-hardware validation.

## User mode

`kestrel-sh` is an interactive U-mode console with:

```text
help  ps  ticks  sleep <ms>  sysinfo  caps  pmp
led  fault  bootsel
```

`uart` and `gpio_server` run as isolated user-space servers rather than inside
the kernel. They communicate through IPC and notification mechanisms protected
by CSpace capabilities.

## Run in QEMU

Install Rust through rustup, QEMU RISC-V, GNU Make and Python 3. The pinned
Rust toolchain and targets are declared in `rust-toolchain.toml`.

| Command | Purpose |
|---|---|
| `make test` | Run integration and interactive UART tests under QEMU. |
| `make run` | Boot the RV64 kernel and open `kestrel-sh`. |
| `make audit` | Run formatting, lint, tests, RV32/RP2350 builds, UF2 checks and Kani verification. |
| `make build-rp2350` | Build the RP2350 ELF and `target/kestrel-rp2350.uf2`. |

For an automated QEMU session:

```sh
timeout 3s make run
```

Exit QEMU manually with `Ctrl-A`, then `X`.

## Raspberry Pi Pico 2 (RP2350)

Build the UF2 image:

```sh
make build-rp2350
```

The UART console is exposed at 115200 baud, 8N1:

| Pico 2 | UART |
|---|---|
| GP0 | UART TX |
| GP1 | UART RX |
| GND | Common ground |

Connect GP0 to the host receiver and GP1 to the host transmitter. The RP2350
image is not yet validated on physical hardware. `bootsel` uses the RP2350 ROM
BOOTSEL service and is platform-unsupported on QEMU.

## Specifications and verification

- [Architecture](specs/architecture.md)
- [Syscalls](specs/syscalls.md)
- [PMP memory model](specs/memory-pmp.md)
- [Traceability](specs/traceability.md)
- [Safety manual](docs/safety-manual.md)

`make audit` writes `target/audit-report.md` only after all verification stages
succeed. Tests cover selected behavior and Kani proves only its modeled
properties; neither constitutes certification or a substitute for independent
hardware and security assessment.

## License

Licensed under either the MIT License or the Apache License, Version 2.0, at
your option. See [LICENSE](LICENSE), [LICENSE-MIT](LICENSE-MIT), and
[LICENSE-APACHE](LICENSE-APACHE).
