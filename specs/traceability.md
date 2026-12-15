# Requirements traceability

The identifiers in this matrix refer to the normative passages in the linked
specifications. Entries are bidirectional: search this table by requirement,
implementation function, test, or proof. A listed test or proof covers the
stated aspect, not necessarily every sentence in the associated passage.
Unlisted coverage is a gap, not evidence of failure or certification.

QEMU tests are the named `#[test_case]` functions in `src/main.rs` (`tests`)
or `src/scheduler.rs` (`scheduler::tests`), executed by `make test` on RV64.
Kani harnesses are `#[kani::proof]` functions executed by `make verify` on the
host model with mocked hardware. Kani uses bounded model checking; its checks
apply only to the harness inputs, assumptions, loop bounds and modeled code.
Neither Kani nor QEMU establishes behavior on all physical implementations.

| Requirement | Implementation | QEMU test evidence | Kani evidence and limitations |
|---|---|---|---|
| [REQ-ARCH-001](architecture.md#execution-and-privilege) | `boot::_start`, `trap::trap_vector`, `user::run_context`, `kmain` | `tests::boot_hart_id_is_zero`, `tests::user_registers_and_trap_stack_are_isolated` | None for privilege transitions or assembly. |
| [REQ-ARCH-002](architecture.md#platform-boundary) | `platform::qemu_virt::QemuVirt` implementation of `PlatformHal` | `tests::clint_time_advances`, `tests::uart_server_writes_from_user_mode` | None; device models are substituted. |
| [REQ-ARCH-003](architecture.md#native-word-width) | `arch::xlen_global_asm`, `platform::qemu_virt::read_counter`, `QemuVirt::timer_set_next_ticks` | `tests::user_registers_and_trap_stack_are_isolated` on RV64; RV32 is build-checked only. | None for assembly or RV32. |
| [REQ-PMP-001](memory-pmp.md#linked-layout) | `src/linker.ld`, `pmp::task_range`, `task::Task::new` | `tests::memory_boundaries_are_page_aligned`, `tests::scheduler_isolates_task_stacks` | `pmp::verification::approved_user_regions_are_isolated_and_wx_free` checks abstract range arithmetic, not linker layout. |
| [REQ-PMP-002](memory-pmp.md#per-task-pmp-policy) | `pmp::init`, `pmp::activate`, `pmp::assert_configured` | `tests::user_cannot_read_kernel_or_uart`, `tests::user_code_and_data_obey_w_x`, `tests::scheduler_rejects_writes_to_other_task_stack`, `tests::uart_mmio_is_not_executable` | `pmp::verification::approved_user_regions_are_isolated_and_wx_free` checks permission constants and abstract ranges, not CSR enforcement. |
| [REQ-PMP-003](memory-pmp.md#per-task-pmp-policy) | `pmp::validate_mmio`, `pmp::encode_napot`, `scheduler::run`, `pmp::activate` | `tests::uart_client_cannot_access_server_mmio`, `tests::uart_client_cannot_write_server_mmio` | `pmp::verification::napot_encoding_rejects_invalid_or_overflowing_ranges`, `pmp::verification::tor_encoding_requires_ordered_four_byte_aligned_bounds`; encoding only, not CSR operations or exclusivity. |
| [REQ-PMP-004](memory-pmp.md#violations) | `trap::trap_handler`, `trap::terminate_user_task` | `tests::user_cannot_read_kernel_or_uart`, `tests::user_code_and_data_obey_w_x` | None for trap dispatch. |
| [REQ-SCHED-001](scheduler-ipc.md#tasks-and-transitions) | `task::Task::new`, `scheduler::Scheduler::save_current`, `scheduler::Scheduler::switch`, `scheduler::run` | `tests::scheduler_supports_four_tasks`, `tests::scheduler_timer_preempts_and_restores_context` | `scheduler::verification::selected_task_is_ready_and_has_highest_priority` covers selection only. |
| [REQ-SCHED-002](scheduler-ipc.md#selection-and-liveness) | `scheduler::Scheduler::next_ready`, `scheduler::Scheduler::switch` | `tests::scheduler_round_robin_yields`, `tests::scheduler_runs_higher_priority_first` | `scheduler::verification::selected_task_is_ready_and_has_highest_priority`; bounded task array, not temporal liveness. |
| [REQ-SCHED-003](scheduler-ipc.md#selection-and-liveness) | `scheduler::Scheduler::switch`, `scheduler::Scheduler::has_future_timer_wait` | `tests::ipc_reports_all_tasks_blocked`, `tests::ipc_reports_blocked_receivers` | None for hardware waits or general deadlock. |
| [REQ-IPC-001](scheduler-ipc.md#synchronous-ipc) | `ipc::send`, `ipc::receive`, `scheduler::handle_ipc` | `tests::ipc_receiver_blocks_before_sender`, `tests::ipc_sender_blocks_before_receiver` | None for rendezvous. |
| [REQ-IPC-002](scheduler-ipc.md#synchronous-ipc) | `ipc::receive`, `ipc::peer_error`, `ipc::peer_terminated` | `tests::ipc_filters_sender_and_receives_any`, `tests::ipc_wakes_waiters_when_peer_exits`, `tests::ipc_rejects_invalid_peers` | `ipc::peer_terminated::verification::terminating_peer_wakes_all_exclusive_ipc_waiters_with_peer_gone` excludes any-sender receive and checks four modeled task slots. |
| [REQ-IPC-003](scheduler-ipc.md#external-interrupts-and-notifications) | `scheduler::run`, `scheduler::Scheduler::claim_external`, `scheduler::ack_irq` | `tests::uart_irq_notifies_owner_and_rejects_nonowner` | None for PLIC ownership and completion. |
| [REQ-IPC-004](scheduler-ipc.md#external-interrupts-and-notifications) | `ipc::wait_notify`, `ipc::receive_or_notify`, `scheduler::Scheduler::claim_external` | `scheduler::tests::notification_wait_returns_and_clears_pending_bits`, `scheduler::tests::combined_receive_preserves_sender_filter_and_notification_priority`, `tests::combined_receive_wakes_for_irq_despite_sender_filter` | None for notification delivery. |
| [REQ-IPC-005](scheduler-ipc.md#external-interrupts-and-notifications) | `user_uart::uart_server_task` (assembly) | `tests::uart_server_buffers_rx_fifo_and_wraps`, `tests::uart_server_reports_overflow_and_preserves_buffered_bytes`, `tests::uart_server_serves_waiting_readers_in_arrival_order` | None for the user driver. |
| [REQ-SYS-001](syscalls.md#system-call-abi) | `trap::trap_handler`, `scheduler::handle_ipc`, `scheduler::sleep_ms` | `tests::user_syscalls_exit_cleanly`, `tests::ipc_receiver_blocks_before_sender`, `tests::scheduler_sleep_zero_yields_without_blocking` | No complete ABI proof; other rows describe partial model checks. |
| [REQ-SYS-002](syscalls.md#error-values-in-a0) | `ipc::peer_error`, `ipc::receive_or_notify`, `trap::trap_handler` | `tests::ipc_rejects_invalid_peers`, `tests::ipc_rejects_already_terminated_peers` | `ipc::peer_terminated::verification::terminating_peer_wakes_all_exclusive_ipc_waiters_with_peer_gone` covers peer termination only. |
| [REQ-SYS-003](syscalls.md#error-values-in-a0) | `trap::trap_handler`, `trap::terminate_user_task` | `tests::user_errors_do_not_terminate_kernel`, `tests::uart_direct_kernel_syscall_is_retired` | None for exception dispatch. |
| [REQ-TIME-001](architecture.md#deterministic-time-and-cpu-budgets) | `trap::trap_handler`, `timer::time`, `platform::qemu_virt::read_counter` | `tests::clint_time_advances`, `tests::scheduler_sleep_wakes_at_deadline_and_restores_priority` | None for hardware monotonicity or the syscall ABI. |
| [REQ-TIME-002](architecture.md#deterministic-time-and-cpu-budgets) | `scheduler::handle_timer`, `scheduler::Scheduler::wake_expired` | `tests::scheduler_cpu_budget_allows_lower_priority_task_to_progress` | None for budget enforcement. |
| [REQ-TIME-003](scheduler-ipc.md#selection-and-liveness) | `scheduler::sleep_deadline`, `scheduler::sleep_ms`, `scheduler::Scheduler::program_next_timer` | `tests::scheduler_sleep_wakes_at_deadline_and_restores_priority`, `tests::scheduler_sleep_zero_yields_without_blocking` | `scheduler::verification::expired_timer_wakes_ready_tasks_and_preserves_priority_without_overflow` checks modeled expiry and selection, not the physical timer. |
| [REQ-TIME-004](scheduler-ipc.md#selection-and-liveness) | `scheduler::handle_timer`, `scheduler::Scheduler::wake_expired` | `tests::scheduler_cpu_budget_allows_lower_priority_task_to_progress` | None for the complete budget policy. |
