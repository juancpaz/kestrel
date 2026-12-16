# Kestrel safety manual

This manual records the trusted computing base (TCB) and the assumptions needed
to assess it. It is not a DO-178C, Common Criteria, or MILS certification and
does not establish freedom from undefined behavior. See
[requirements and evidence](../specs/traceability.md) for the actual scope of
tests and bounded proofs.

## Trust and threat model

The kernel and its linked machine-mode assembly, linker script, compiler,
boot environment and selected platform hardware are trusted. User tasks may
issue arbitrary syscalls and access arbitrary addresses, but cannot modify the
kernel, PMP configuration, timer, PLIC or other tasks' private memory when the
documented hardware and boot assumptions hold. QEMU and RP2350 support two
harts with per-hart stacks, trap state, timers and PMP CSRs; one ticket
spinlock serializes shared scheduler and task state. RP2350 Core 1 startup
uses the boot-ROM SIO FIFO handshake with bounded polling; a failed launch
leaves the primary hart schedulable. PMP entries are unlocked and do not
protect the kernel from malicious or faulty M-mode code. There is no secure
boot, loader, cryptographic isolation, side-channel defense or proof against
all hardware faults.

* **Spatial separation and W^X:** `pmp::init` and `pmp::activate` install
  shared RX code, private RW task memory, an optional RW MMIO grant and a
  catch-all deny. The linker and PMP hardware must implement the stated layout
  and encodings. Tests exercise representative violations; Kani reasons about
  selected range and permission arithmetic, not hardware enforcement.
  The shared U-mode code region is an aligned 16 KiB NAPOT mapping on RP2350
  and a TOR range on QEMU. The shell's first 1 KiB of its own private task
  region is reserved for zero-initialized fixed history/editing state; its
  downward-growing stack must not overlap this range. `Task::new` clears the
  entire private slot before the shell starts.
  On RP2350, only `gpio_server` receives the 32-byte SIO GPIO output window;
  M-mode configures the GP25 mux and pad. The U-mode server is trusted to write
  only the GP25 output bit because PMP cannot constrain individual register
  bits. QEMU gives the server no MMIO and uses its IPC-backed simulated state.
* **IRQ ownership:** `scheduler::run_smp` rejects duplicate or unrepresentable
  IRQ owners. The scheduler records a claim until the owner acknowledges it or
  exits. IRQ waits and acknowledgements also require a matching capability;
  delegation does not transfer IRQ ownership. The interrupt controller and device must conform
  to the platform contract.
* **Capability authority:** each task's CSpace resides in kernel memory.
  Operations resolve local handles and check object type and rights before
  accessing the selected resource. Grants require `GRANT`, a `SEND` capability
  to the recipient, and an empty slot; rights are intersected, not amplified.
  Boot configuration is trusted, handles can be guessed but cannot create
  authority, and there is no revocation or recipient consent mechanism.
* **Temporal interference:** timer-driven preemption and optional task budgets
  throttle a continuously running budget-limited task. The quantum-based
  accounting is not a precise CPU-time measurement or a hardware watchdog.
  M-mode hangs, disabled interrupts, an indefinitely slow interrupt handler,
  shared hardware contention and timing side channels are outside this bound.
* **Global blockage:** each hart may idle independently while the other
  continues scheduling. The single-hart test scheduler reports `Deadlocked`
  when no task is ready and no IRQ or future deadline can wake one. This is a
  state-based check, not a general deadlock detector; waits on absent external
  events may remain blocked indefinitely.
* **Watchdog and panic path:** RP2350 arms the hardware watchdog for 2000 ms
  and Hart 0 reloads it on scheduler timer progress and idle. The tick source,
  reset-selection register and watchdog control are platform-specific MMIO;
  startup and reset must be validated on the physical board. Panic diagnostics
  use direct polling UART writes, bypassing locks and formatting, and an atomic
  flag permits one hart to own the record. A stalled UART can still stall panic
  reporting; RP2350 then triggers watchdog reset, while QEMU halts in `wfi`.

## Rust unsafe inventory

Each explicit unsafe block has a local `SAFETY` rationale. The audit report
counts source blocks, including mutually exclusive RV32/RV64 and test-only
blocks; it is not a count of the blocks executed in a given binary. The
following inventory identifies their owning functions and the reason each
operation belongs in the TCB:

| Location | Operations and necessary assumptions |
|---|---|
| `main::run_demo`, `tests::boot_hart_id_is_zero` | Read machine CSRs or execute WFI on the current hart in M-mode. |
| `tests::set_uart_loopback` | Byte-wide volatile access to QEMU's UART MCR from M-mode outside task execution. |
| `platform::qemu_virt::{read_counter, shutdown}` and `QemuVirt` HAL methods | Volatile accesses use the QEMU `virt` register map, correct widths and alignment; CSRs and WFI run in M-mode. RV32 counter and comparator operations require the documented split-register protocol. |
| `platform::rp2350::{read32, write32}` and `Rp2350` HAL methods | Volatile accesses are limited to listed aligned RP2350 registers; M-mode owns the Hazard3 interrupt CSRs. SIO FIFO startup uses `FIFO_ST`, `FIFO_WR`, and `FIFO_RD`, validates each echo with a finite poll bound, and issues Hazard3's SDK `SEV` primitive (`slt x0, x0, x1`). SIO software-interrupt set/clear bits and the current hart's machine-timer comparator are used only for the checked hart. UART0 access control permits core 0, and PMP further restricts user access. GP25 pad isolation, function selection and initial output state depend on the RP2350 register map and board wiring. I2C0 reset release and GP4/GP5 mux/pad setup use M-mode-only register access; the I2C0 controller block itself is mapped RW/NX only to `i2c_server`. Oscillator, clocks, reset, IRQ and timer behavior depend on board hardware and reset state. `boot_select` reads the documented ROM lookup entry, resolves the RISC-V `RB` reboot function, and calls it with BOOTSEL and no-return-on-success flags; the function-pointer ABI and ROM layout must match the RP2350 revision. |
| `platform::rp2350::fifo_exchange`, `launch_secondary_hart` | The boot ROM is waiting for Core 1 launch words; the primary uses the documented six-word order, verifies each echo, and does not continue on a mismatched or timed-out response. The vector table, Core 1 stack and `_start_secondary` entry are linked kernel symbols within the RP2350 image. |
| `platform::rp2350::{watchdog_init,watchdog_kick,watchdog_reboot}` | The aligned WATCHDOG, TICKS and PSM addresses are RP2350 M-mode registers; initialization sets the documented 1 MHz tick and 24-bit load range, preserves oscillator blocks across watchdog reset, and enables or triggers only the intended watchdog behavior. |
| `boot::_start`, `boot::_start_secondary`, `kmain`, `ksecondary_main` | Boot assembly and platform release operations must assign distinct aligned stacks, initialize shared state only on hart 0, and release only hart 1 after shared scheduler state is ready. Both entries initialize per-hart trap/timer/PMP state before U-mode. |
| `cpu::PerCpu` | Atomic per-hart state assumes supported `mhartid` values are 0 and 1 and callers validate indices before access. `active_harts` counts only records published after per-hart initialization. |
| `sync::SpinLock::{lock, try_lock}`, `SpinLockGuard::{deref, deref_mut, drop}` | `UnsafeCell` access relies on unique ticket ownership and Acquire/Release ordering. Kernel callers disable local interrupts before acquiring the global lock, do not nest it, and release it before U-mode entry or waiting. |
| `pmp::{write_config, read_config, sync_pmp, init, activate, assert_configured}` | M-mode PMP CSR and fence operations depend on valid linker bounds, checked encodings, the QEMU CPU's per-hart PMP implementation and ordered context switching. Each hart configures its own CSR state before user entry. |
| RP2350 `pmp::{init, activate, assert_configured}` | Hazard3 supports the configured NAPOT encodings, 32-byte granularity, entry priority and catch-all denial. Linker bounds, PMP CSR readback and ordered context switches are required; readback alone does not establish hardware isolation. The aligned 4 KiB I2C0 grant is permitted only for task 5, while task 1 (`kestrel-sh`) has no I2C0 mapping. |
| `task::Task::new` | Zeroes one of the six validated linker-reserved private task slots before U-mode execution; each slot must remain disjoint and aligned for its platform PMP encoding. |
| `scheduler::{Scheduler::switch, InterruptGuard::new, InterruptGuard::drop, with_state, run, run_hart, task_info}` | WFI and CSRs require M-mode. Shared scheduler mutation is serialized by `KernelLock`; local interrupts are disabled before acquisition, and SMP idle waiting occurs after releasing the guard. Entering U-mode requires the uniquely assigned task's validated context and active per-hart PMP/trap state. `task_info` writes only after checking the entire destination against the caller's private RAM, and handles unaligned destinations. |
| `timer::{init, start_scheduler_timer, restore_timer, arm_test_interrupt, disarm_test_interrupt, handle_interrupt}` | M-mode timer CSR operations and test-only byte-wide UART accesses rely on configured traps and QEMU `virt` MMIO. |
| `trap::{init_hart, assert_ready, finish_user_task, trap_handler}` | Per-hart M-mode CSR operations depend on the trusted trap-frame layout, vector, return assembly, valid saved context and four-byte `ecall`. |
| `panic::panic` | M-mode CSR reads capture the current hart and trap state; `PANIC_IN_PROGRESS` elects a single UART writer without acquiring kernel locks. Direct byte writes use the platform's polling UART. The RP2350 watchdog trigger must remain functional after the record; QEMU halts with WFI. |
| `user::{run, run_context, run_saved, enter_user_mode}` | New-task initialization and complete saved-context restoration require validated linker regions and entry addresses, configured per-hart PMP and trap state, and the trusted kernel return frame. |
| `user_i2c::i2c_server_task` (`global_asm!`) | The RP2350 driver's volatile loads/stores are U-mode assembly and are safe only while PMP grants the exact aligned I2C0 block to task 5. Initialization is M-mode and configures only the documented I2C0 registers and GP4/GP5 pads. Probe addresses are bounded to 7-bit non-reserved values, each controller wait has a finite poll count, and QEMU uses the deterministic in-server model without MMIO. The server and shell exchange fixed IPC payloads; the shell never receives an I2C mapping. |

`user::run_context`, `user::run_saved` and `user::enter_user_mode` are unsafe functions with
caller obligations; the Kani-only substitute for `run_context` does not execute
hardware. `unsafe extern` declarations denote external assembly entry points;
their safety is established by the actual call sites, not by their types alone.
`global_asm!` in `boot`, `arch`, `trap`, `user`, `user_ipc_tests`, `user_uart`,
`user_gpio`, `user_i2c` and `user_shell` is also trusted even though it does not appear as
a Rust `unsafe` block. Assembly correctness, stack alignment, privilege
transitions, hardware memory ordering and the absence of re-entrant scheduler
accesses require independent review and target-specific evidence. On RP2350,
`boot::_flash_start` copies the linked image from XIP flash into SRAM before executing it. The
boot ROM, flash configuration and boot block are trusted; RISC-V secure boot
is not provided. Hazard3 reports `mtval = 0`, so the faulting address is not
available. The RP2350 image has only been build-checked: boot, UART, timer,
interrupts, PMP enforcement and isolation still require physical-board tests.

## Tool caveats: Kani 0.68.0

The audit accepts only the following specific diagnostics from Kani 0.68.0:

1. The driver injects `feature(register_tool)` and forces its unstable-feature
   warning with `--force-warn unstable_features`.
2. Its code generator reports unsupported `caller_location` at
   `core/src/panic/location.rs`.
3. It reports the unsupported `rust_begin_unwind` foreign function at
   `core::panicking::panic_nounwind_fmt::runtime`.

The audit checks the exact version, warning signatures and construct counts.
Kani can emit or replay the known warnings in both the verification phase and
the separate `cargo kani --only-codegen --debug` phase; the report records
where each warning was observed. If either phase reports unsupported
constructs, diagnostic output must identify their core panic locations, and
every reported unsupported codegen location and foreign symbol is checked.
Missing or unexpected diagnostic evidence fails the audit. This separate
diagnostic compilation does not replace or alter the `make verify` proofs.
The location check is not a complete transitive call-graph proof.
Kani 0.68.0 treats atomic operations sequentially and does not model concurrent
hart interleavings. The lock harness therefore checks bounded operation
sequences and API invariants, not the hardware-level mutual exclusion of
simultaneous callers; the QEMU SMP integration exercises the implementation
but is not a formal concurrency proof.

Kani fails verification if an unsupported construct is reachable within a
harness's modeled bounds and assumptions. Successful harnesses therefore do
not establish unrestricted hardware or assembly correctness. All other
warnings, including warnings from Rust and Clippy, fail the audit. Full
verification and diagnostic output is retained with the report; the accepted
deviations are listed explicitly rather than hidden.
