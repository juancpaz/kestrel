# Project Architecture & Rules: Kestrel (`kestrel`) — RISC-V Bare-Metal Microkernel

- **Project Name:** `kestrel` (default artifact: `target/riscv64gc-unknown-none-elf/debug/kestrel`).
- **Targets:** `riscv64gc-unknown-none-elf` and `riscv32imac-unknown-none-elf`, running bare-metal (`#![no_std]`, `#![no_main]`) on QEMU (`-machine virt -bios none`). Run `make check-rv32` to build RV32.
- **Platform:** Board-specific hardware is implemented by `PlatformHal` in `src/platform/qemu_virt.rs`. Notification masks and packed UART writes occupy one native register, limiting supported notification IRQs to `1..usize::BITS` and writes to `size_of::<usize>()` bytes.
- **Architectural source of truth:** `specs/` defines the current architecture and contracts. Functional changes in `src/` must not contradict these specifications. When adding a syscall, task state, or platform interface, update the contract in `specs/` first, then update implementation and tests.
- **Required verification:** Run `make test`, `make run`, and `make check-rv32`; all must pass without warnings. Wrap automated QEMU execution in a three-second timeout.
- **Memory Map (QEMU `virt`):**
  - RAM starts at `0x80000000`.
  - UART NS16550A is memory-mapped at `0x10000000`.
  - CLINT (Core Local Interruptor) is memory-mapped at `0x02000000` (`mtime` at `0x0200BFF8`, `mtimecmp` for hart 0 at `0x02004000`).
  - PLIC is memory-mapped at `0x0C000000`; the UART uses IRQ 10.
  - `sifive_test` poweroff/exit MMIO device is at `0x00100000`.
- **Code Standards:**
  - All identifiers, crate names, comments, commit messages, and documentation must be in English.
  - Explain reasoning and steps to the user in Spanish.
  - Zero external crate dependencies unless explicitly requested; rely on `core` and inline/global assembly (`core::arch::global_asm!`, `core::arch::asm!`).
  - Never leave placeholders, `todo!()`, or unimplemented stubs.
  - Always use `panic = "abort"` in `Cargo.toml` profiles.
- **Execution in Agent Terminal:**
  - When testing QEMU from an automated terminal command, always wrap it with `timeout 3s` so the emulator exits cleanly without hanging the shell.

