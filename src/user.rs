use core::arch::asm;
use core::ptr::{addr_of, addr_of_mut, write_bytes};

pub const SYS_EXIT: usize = 2;
pub const SYS_YIELD: usize = 3;
pub const SYS_SEND: usize = 4;
pub const SYS_RECV: usize = 5;
pub const SYS_WAIT_NOTIFY: usize = 6;
pub const SYS_ACK_IRQ: usize = 7;
pub const SYS_RECV_OR_NOTIFY: usize = 8;
pub const SYS_GET_TICKS: usize = 9;
pub const SYS_SLEEP_MS: usize = 10;
pub const SYS_TASK_INFO: usize = 11;
pub const SYS_CAP_GRANT: usize = 12;
pub const SYS_SYSINFO: usize = 13;
pub const SYS_CAP_INFO: usize = 14;
pub const SYS_PMP_INFO: usize = 15;
pub const SYS_BOOTSEL: usize = 16;
pub const SYS_RECV_TIMEOUT: usize = 17;
pub const SYS_SEND_TIMEOUT: usize = 18;

xlen_global_asm!(
    r#"
    .section .text
    .global run_user_context
run_user_context:
    addi sp, sp, -{user_frame}
    REG_STORE ra, 0, sp
    REG_STORE gp, 1, sp
    REG_STORE tp, 2, sp
    REG_STORE s0, 3, sp
    REG_STORE s1, 4, sp
    REG_STORE s2, 5, sp
    REG_STORE s3, 6, sp
    REG_STORE s4, 7, sp
    REG_STORE s5, 8, sp
    REG_STORE s6, 9, sp
    REG_STORE s7, 10, sp
    REG_STORE s8, 11, sp
    REG_STORE s9, 12, sp
    REG_STORE s10, 13, sp
    REG_STORE s11, 14, sp
    csrrci t0, mstatus, 8
    REG_STORE t0, 15, sp
    csrw mscratch, sp
    j enter_user_mode

    .global run_saved_context
run_saved_context:
    addi sp, sp, -{user_frame}
    REG_STORE ra, 0, sp
    REG_STORE gp, 1, sp
    REG_STORE tp, 2, sp
    REG_STORE s0, 3, sp
    REG_STORE s1, 4, sp
    REG_STORE s2, 5, sp
    REG_STORE s3, 6, sp
    REG_STORE s4, 7, sp
    REG_STORE s5, 8, sp
    REG_STORE s6, 9, sp
    REG_STORE s7, 10, sp
    REG_STORE s8, 11, sp
    REG_STORE s9, 12, sp
    REG_STORE s10, 13, sp
    REG_STORE s11, 14, sp
    csrrci t0, mstatus, 8
    REG_STORE t0, 15, sp
    csrw mscratch, sp
    mv t0, a0
    REG_LOAD t1, 32, t0
    csrw mepc, t1
    li t1, 0x1800
    csrc mstatus, t1
    # RP2350-E7 requires MIE to remain enabled even in U-mode.
    .if {rp2350}
    li t1, 0x80
    csrs mstatus, t1
    .endif
    REG_LOAD ra, 1, t0
    REG_LOAD gp, 3, t0
    REG_LOAD tp, 4, t0
    REG_LOAD t1, 6, t0
    REG_LOAD t2, 7, t0
    REG_LOAD s0, 8, t0
    REG_LOAD s1, 9, t0
    REG_LOAD a0, 10, t0
    REG_LOAD a1, 11, t0
    REG_LOAD a2, 12, t0
    REG_LOAD a3, 13, t0
    REG_LOAD a4, 14, t0
    REG_LOAD a5, 15, t0
    REG_LOAD a6, 16, t0
    REG_LOAD a7, 17, t0
    REG_LOAD s2, 18, t0
    REG_LOAD s3, 19, t0
    REG_LOAD s4, 20, t0
    REG_LOAD s5, 21, t0
    REG_LOAD s6, 22, t0
    REG_LOAD s7, 23, t0
    REG_LOAD s8, 24, t0
    REG_LOAD s9, 25, t0
    REG_LOAD s10, 26, t0
    REG_LOAD s11, 27, t0
    REG_LOAD t3, 28, t0
    REG_LOAD t4, 29, t0
    REG_LOAD t5, 30, t0
    REG_LOAD t6, 31, t0
    REG_LOAD sp, 2, t0
    REG_LOAD t0, 5, t0
    mret

    .global user_resume
user_resume:
    REG_LOAD t0, 15, sp
    REG_LOAD ra, 0, sp
    REG_LOAD gp, 1, sp
    REG_LOAD tp, 2, sp
    REG_LOAD s0, 3, sp
    REG_LOAD s1, 4, sp
    REG_LOAD s2, 5, sp
    REG_LOAD s3, 6, sp
    REG_LOAD s4, 7, sp
    REG_LOAD s5, 8, sp
    REG_LOAD s6, 9, sp
    REG_LOAD s7, 10, sp
    REG_LOAD s8, 11, sp
    REG_LOAD s9, 12, sp
    REG_LOAD s10, 13, sp
    REG_LOAD s11, 14, sp
    addi sp, sp, {user_frame}
    andi t0, t0, 8
    beqz t0, 1f
    csrsi mstatus, 8
1:
    ret

    .section .user.text,"ax"
    .option push
    .option norelax
    .balign 4
    .global user_demo
user_demo:
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp

    .balign 4
    .global task_alpha
task_alpha:
    li a7, {sys_yield}
    ecall
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp

    .global task_beta
task_beta:
    li a7, {sys_yield}
    ecall
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp

    .option pop
"#,
    sys_exit = const SYS_EXIT,
    sys_yield = const SYS_YIELD,
    user_frame = const 16 * core::mem::size_of::<usize>(),
    rp2350 = const cfg!(feature = "platform-rp2350") as usize,
);

#[cfg(test)]
xlen_global_asm!(
    r#"
    .section .user.text,"ax"
    .option push
    .option norelax
    .balign 4
    .global user_read_kernel
user_read_kernel:
    la t0, _data_start
    lbu t1, 0(t0)
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp

    .global user_read_storage
user_read_storage:
    la t0, _user_storage_bss
    lbu t1, 0(t0)
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp

    .global user_read_uart
user_read_uart:
    li t0, {uart_base}
    lbu t1, 0(t0)
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp

    .global user_write_code
user_write_code:
    la t0, user_demo
    sb zero, 0(t0)
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp

    .global user_execute_data
user_execute_data:
    la t0, _user_data_start
    jr t0

    .global user_check_registers
user_check_registers:
    bnez ra, .Lregister_failure
    bnez gp, .Lregister_failure
    bnez tp, .Lregister_failure
    bnez t0, .Lregister_failure
    bnez t1, .Lregister_failure
    bnez t2, .Lregister_failure
    bnez s0, .Lregister_failure
    bnez s1, .Lregister_failure
    bnez a0, .Lregister_failure
    bnez a1, .Lregister_failure
    bnez a2, .Lregister_failure
    bnez a3, .Lregister_failure
    bnez a4, .Lregister_failure
    bnez a5, .Lregister_failure
    bnez a6, .Lregister_failure
    bnez a7, .Lregister_failure
    bnez s2, .Lregister_failure
    bnez s3, .Lregister_failure
    bnez s4, .Lregister_failure
    bnez s5, .Lregister_failure
    bnez s6, .Lregister_failure
    bnez s7, .Lregister_failure
    bnez s8, .Lregister_failure
    bnez s9, .Lregister_failure
    bnez s10, .Lregister_failure
    bnez s11, .Lregister_failure
    bnez t3, .Lregister_failure
    bnez t4, .Lregister_failure
    bnez t5, .Lregister_failure
    bnez t6, .Lregister_failure
    addi sp, sp, -16
    REG_LOAD t1, 0, sp
    bnez t1, .Lregister_failure
    li t0, 0x55
    REG_STORE t0, 0, sp
    REG_LOAD t1, 0, sp
    bne t0, t1, .Lregister_failure
    li sp, 0
    li gp, -1
    li tp, -1
    li a0, 0
    j .Lregister_exit
.Lregister_failure:
    li a0, 1
.Lregister_exit:
    li a7, {sys_exit}
    ecall
    unimp

    .global user_wait_for_timer
user_wait_for_timer:
    li t0, 5000000
4:
    addi t0, t0, -1
    bnez t0, 4b
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp

    .global user_sleep_high
user_sleep_high:
    li a7, {sys_get_ticks}
    ecall
    mv s0, a0
    li a0, 20
    li a7, {sys_sleep_ms}
    ecall
    li a7, {sys_get_ticks}
    ecall
    sub a0, a0, s0
    li a7, {sys_exit}
    ecall
    unimp

    .global user_sleep_low
user_sleep_low:
    li a7, {sys_get_ticks}
    ecall
    li t0, 400000
    add s1, a0, t0
5:
    li a7, {sys_get_ticks}
    ecall
    bltu a0, s1, 5b
    li a0, 42
    li a7, {sys_exit}
    ecall
    unimp

    .global user_sleep_zero_alpha
user_sleep_zero_alpha:
    li a0, 0
    li a7, {sys_sleep_ms}
    ecall
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp

    .global user_sleep_zero_beta
user_sleep_zero_beta:
    li a0, 2
    li a7, {sys_exit}
    ecall
    unimp

    .global user_budget_high
user_budget_high:
    li a7, {sys_get_ticks}
    ecall
    li t0, 200000
    add s1, a0, t0
6:
    li a7, {sys_get_ticks}
    ecall
    bltu a0, s1, 6b
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp

    .global user_budget_low
user_budget_low:
    li a0, 77
    li a7, {sys_exit}
    ecall
    unimp

    .global user_unknown_syscall
user_unknown_syscall:
    li a7, 99
    ecall
    unimp

    .global user_illegal_instruction
user_illegal_instruction:
    unimp

    .global user_preempt_alpha
user_preempt_alpha:
    li s0, 0x1234
    li s1, 0x5678
    li a2, 0x2345
    li t1, 0x3456
    mv s3, sp
    li t0, 50000000
6:
    addi t0, t0, -1
    bnez t0, 6b
    li t2, 0x1234
    bne s0, t2, .Lpreempt_failure
    li t2, 0x5678
    bne s1, t2, .Lpreempt_failure
    li t2, 0x2345
    bne a2, t2, .Lpreempt_failure
    li t2, 0x3456
    bne t1, t2, .Lpreempt_failure
    bne sp, s3, .Lpreempt_failure
    li a0, 0
    j .Lpreempt_exit
.Lpreempt_failure:
    li a0, 1
.Lpreempt_exit:
    li a7, {sys_exit}
    ecall
    unimp

    .global user_preempt_beta
user_preempt_beta:
    li s0, -1
    li s1, -1
    li a2, -1
    li t1, -1
    li s3, -1
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp

    .global user_isolation_alpha
user_isolation_alpha:
    addi sp, sp, -16
    li t0, 42
    REG_STORE t0, 0, sp
    li a7, {sys_yield}
    ecall
    REG_LOAD t1, 0, sp
    li t2, 42
    bne t1, t2, .Lisolation_failure
    li a0, 0
    j .Lisolation_exit
.Lisolation_failure:
    li a0, 1
.Lisolation_exit:
    li a7, {sys_exit}
    ecall
    unimp

    .global user_isolation_beta
user_isolation_beta:
    la t0, _user_end
    addi t0, t0, -16
    REG_LOAD t1, 0, t0
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp

    .global user_isolation_alpha_write
user_isolation_alpha_write:
    li a7, {sys_yield}
    ecall
    la t0, _user_end
    li t1, {task_stack_offset}
    add t0, t0, t1
    REG_STORE zero, 0, t0
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp

    .global user_isolation_beta_owner
user_isolation_beta_owner:
    addi sp, sp, -16
    li t0, 85
    REG_STORE t0, 0, sp
    li a7, {sys_yield}
    ecall
    REG_LOAD t1, 0, sp
    li t2, 85
    bne t1, t2, .Lowner_failure
    li a0, 0
    j .Lowner_exit
.Lowner_failure:
    li a0, 1
.Lowner_exit:
    li a7, {sys_exit}
    ecall
    unimp

    .global user_task_info_valid
user_task_info_valid:
    addi sp, sp, -80
    li a0, 0
    addi a1, sp, 1
    li a2, 5
    li a7, {sys_task_info}
    ecall
    bnez a0, .Linfo_failure
    lbu t0, 1(sp)
    bnez t0, .Linfo_failure
    lbu t0, 9(sp)
    li t1, 1
    bne t0, t1, .Linfo_failure
    lbu t0, 17(sp)
    bne t0, t1, .Linfo_failure
    lbu t0, 41(sp)
    li t1, 2
    bne t0, t1, .Linfo_failure
    li a0, 5
    addi a1, sp, 1
    li a2, 5
    li a7, {sys_task_info}
    ecall
    li t0, -5
    bne a0, t0, .Linfo_failure
    li a0, 3
    li a2, 5
    li a7, {sys_task_info}
    ecall
    li t0, -5
    bne a0, t0, .Linfo_failure
    li a0, 0
    j .Linfo_exit

    .global user_task_info_denied
user_task_info_denied:
    li a0, -1
    li a1, -1
    li a2, 5
    li a7, {sys_task_info}
    ecall
    li t0, -6
    bne a0, t0, .Linfo_failure
    li a0, 0
    j .Linfo_exit

    .global user_task_info_invalid_address
user_task_info_invalid_address:
    li a0, 0
    li a1, -1
    li a2, 5
    li a7, {sys_task_info}
    ecall
    j .Linfo_failure

    .global user_task_info_kernel_address
user_task_info_kernel_address:
    li a0, 0
    li a1, 0x80000000
    li a2, 5
    li a7, {sys_task_info}
    ecall
    j .Linfo_failure

    .global user_task_info_crossing_boundary
user_task_info_crossing_boundary:
    li a0, 0
    addi a1, sp, -8
    li a2, 5
    li a7, {sys_task_info}
    ecall
    j .Linfo_failure

    .global user_diagnostics_sysinfo_bad_pointer
user_diagnostics_sysinfo_bad_pointer:
    li a0, -1
    li a7, {sys_sysinfo}
    ecall
    li t0, -1
    bne a0, t0, .Linfo_failure
    li a0, 0
    j .Linfo_exit

    .global user_diagnostics_cap_info_bad_pointer
user_diagnostics_cap_info_bad_pointer:
    li a0, 0
    li a1, 0
    li a2, -1
    li a7, {sys_cap_info}
    ecall
    li t0, -1
    bne a0, t0, .Linfo_failure
    li a0, 0
    j .Linfo_exit

    .global user_diagnostics_pmp_info_bad_pointer
user_diagnostics_pmp_info_bad_pointer:
    li a0, 0
    li a1, 1
    li a2, -1
    li a7, {sys_pmp_info}
    ecall
    li t0, -1
    bne a0, t0, .Linfo_failure
    li a0, 0
    j .Linfo_exit

    .global user_diagnostics_unauthorized
user_diagnostics_unauthorized:
    li t0, -6
    li a0, -1
    li a7, {sys_sysinfo}
    ecall
    bne a0, t0, .Linfo_failure
    li a0, 0
    li a1, -1
    li a2, -1
    li a7, {sys_cap_info}
    ecall
    bne a0, t0, .Linfo_failure
    li a0, 1
    li a1, -1
    li a2, -1
    li a7, {sys_pmp_info}
    ecall
    bne a0, t0, .Linfo_failure
    li a7, {sys_bootsel}
    ecall
    bne a0, t0, .Linfo_failure
    li a0, 0
    j .Linfo_exit

    .global user_diagnostics_target_validation
user_diagnostics_target_validation:
    li t0, -1
    li a0, {max_tasks}
    li a1, 0
    mv a2, sp
    li a7, {sys_cap_info}
    ecall
    bne a0, t0, .Linfo_failure
    li a0, {max_tasks}
    li a1, 0
    mv a2, sp
    li a7, {sys_pmp_info}
    ecall
    bne a0, t0, .Linfo_failure
    li t0, -5
    li a0, 1
    li a1, 0
    mv a2, sp
    li a7, {sys_cap_info}
    ecall
    bne a0, t0, .Linfo_failure
    li a0, 1
    li a1, 0
    mv a2, sp
    li a7, {sys_pmp_info}
    ecall
    bne a0, t0, .Linfo_failure
    li a0, 0
    j .Linfo_exit

    .global user_receive_timeout
user_receive_timeout:
    li a0, 0
    li a1, 1
    li a7, {sys_recv_timeout}
    ecall
    li t0, -9
    bne a0, t0, .Linfo_failure
    li a0, 0
    j .Linfo_exit

    .global user_send_timeout
user_send_timeout:
    li a0, 0
    li a1, 0x55
    li a5, 0
    li a7, {sys_send_timeout}
    ecall
    li t0, -9
    bne a0, t0, .Linfo_failure
    li a0, 0
    li a1, 0x55
    li a5, 1
    li a7, {sys_send_timeout}
    ecall
    li t0, -9
    bne a0, t0, .Linfo_failure
    li a0, 1
    li a5, 0
    li a7, {sys_send_timeout}
    ecall
    li t0, -7
    bne a0, t0, .Linfo_failure
    li t0, {timeout_overflow_case}
    beqz t0, .Lsend_timeout_no_overflow
    li a0, 0
    li a5, -1
    li a7, {sys_send_timeout}
    ecall
    li t0, -1
    bne a0, t0, .Linfo_failure
.Lsend_timeout_no_overflow:
    li a0, 10
    li a7, {sys_sleep_ms}
    ecall
    bnez a0, .Linfo_failure
    li a0, 0
    j .Linfo_exit

    .global user_send_timeout_receiver
user_send_timeout_receiver:
    li a0, 3
    li a7, {sys_sleep_ms}
    ecall
    bnez a0, .Linfo_failure
    li a0, 0
    li a1, 0
    li a7, {sys_recv_timeout}
    ecall
    li t0, -9
    bne a0, t0, .Linfo_failure
    li a0, 0
    j .Linfo_exit
.Linfo_failure:
    li a0, 1
.Linfo_exit:
    li a7, {sys_exit}
    ecall
    unimp
    .option pop
"#,
    sys_exit = const SYS_EXIT,
    sys_yield = const SYS_YIELD,
    sys_get_ticks = const SYS_GET_TICKS,
    sys_sleep_ms = const SYS_SLEEP_MS,
    sys_task_info = const SYS_TASK_INFO,
    sys_sysinfo = const SYS_SYSINFO,
    sys_cap_info = const SYS_CAP_INFO,
    sys_pmp_info = const SYS_PMP_INFO,
    sys_bootsel = const SYS_BOOTSEL,
    sys_recv_timeout = const SYS_RECV_TIMEOUT,
    sys_send_timeout = const SYS_SEND_TIMEOUT,
    timeout_overflow_case = const (usize::BITS == 64) as usize,
    max_tasks = const crate::task::MAX_TASKS,
    uart_base = const crate::task::MmioRegion::UART.start,
    task_stack_offset = const crate::pmp::TASK_MEMORY_SIZE - 16,
);

pub use crate::task::TaskResult as UserResult;

extern "C" {
    static _user_start: u8;
    static _user_code_end: u8;
    static mut _user_data_start: u8;
    static _user_end: u8;
    fn run_user_context(entry: usize, user_sp: usize) -> UserResult;
    pub fn user_demo();
    #[cfg(test)]
    pub fn task_alpha();
    #[cfg(test)]
    pub fn task_beta();
    #[cfg(test)]
    pub fn user_read_kernel();
    #[cfg(test)]
    pub fn user_read_uart();
    #[cfg(test)]
    pub fn user_write_code();
    #[cfg(test)]
    pub fn user_execute_data();
    #[cfg(test)]
    pub fn user_check_registers();
    #[cfg(test)]
    pub fn user_wait_for_timer();
    #[cfg(test)]
    pub fn user_sleep_high();
    #[cfg(test)]
    pub fn user_sleep_low();
    #[cfg(test)]
    pub fn user_sleep_zero_alpha();
    #[cfg(test)]
    pub fn user_sleep_zero_beta();
    #[cfg(test)]
    pub fn user_budget_high();
    #[cfg(test)]
    pub fn user_budget_low();
    #[cfg(test)]
    pub fn user_unknown_syscall();
    #[cfg(test)]
    pub fn user_illegal_instruction();
    #[cfg(test)]
    pub fn user_preempt_alpha();
    #[cfg(test)]
    pub fn user_preempt_beta();
    #[cfg(test)]
    pub fn user_isolation_alpha();
    #[cfg(test)]
    pub fn user_isolation_beta();
    #[cfg(test)]
    pub fn user_isolation_alpha_write();
    #[cfg(test)]
    pub fn user_isolation_beta_owner();
    #[cfg(test)]
    pub fn user_task_info_valid();
    #[cfg(test)]
    pub fn user_task_info_denied();
    #[cfg(test)]
    pub fn user_task_info_invalid_address();
    #[cfg(test)]
    pub fn user_task_info_kernel_address();
    #[cfg(test)]
    pub fn user_task_info_crossing_boundary();
    #[cfg(test)]
    pub fn user_diagnostics_sysinfo_bad_pointer();
    #[cfg(test)]
    pub fn user_diagnostics_cap_info_bad_pointer();
    #[cfg(test)]
    pub fn user_diagnostics_pmp_info_bad_pointer();
    #[cfg(test)]
    pub fn user_diagnostics_unauthorized();
    #[cfg(test)]
    pub fn user_diagnostics_target_validation();
    #[cfg(test)]
    pub fn user_receive_timeout();
    #[cfg(test)]
    pub fn user_read_storage();
    #[cfg(test)]
    pub fn user_send_timeout();
    #[cfg(test)]
    pub fn user_send_timeout_receiver();
}

pub fn run(entry: usize) -> UserResult {
    let start = addr_of!(_user_start) as usize;
    let code_end = addr_of!(_user_code_end) as usize;
    let data_start = addr_of_mut!(_user_data_start);
    let user_sp = addr_of!(_user_end) as usize;
    let (task_start, task_end) = crate::pmp::task_range(0);
    assert!(entry >= start && entry < code_end && entry.is_multiple_of(2));
    assert!(user_sp.is_multiple_of(16));
    assert_eq!(data_start as usize, task_start);
    assert_eq!(user_sp, task_end);
    crate::trap::assert_ready();
    crate::pmp::activate(0, None);
    // SAFETY: The linker reserves this task's data region, and the checked
    // entry, stack alignment, trap vector, and PMP configuration permit entry.
    unsafe {
        write_bytes(data_start, 0, task_end - task_start);
        run_context(entry, user_sp)
    }
}

/// # Safety
///
/// The entry and stack must belong to the active task, and its PMP and trap
/// configuration must already be installed. The assembly guards interrupts
/// while preparing the trusted return context.
pub(crate) unsafe fn run_context(entry: usize, user_sp: usize) -> UserResult {
    // SAFETY: The caller guarantees the assembly entry's context preconditions.
    unsafe { run_user_context(entry, user_sp) }
}

/// # Safety
///
/// The caller must configure PMP and traps, validate both addresses, and prepare
/// `mscratch` with a trusted kernel return context.
#[no_mangle]
pub unsafe extern "C" fn enter_user_mode(entry: usize, user_sp: usize) -> ! {
    // SAFETY: The caller establishes the documented PMP, trap, entry and stack
    // invariants; mret transfers control without returning to this Rust frame.
    unsafe {
        asm!(
            "csrw mepc, a0",
            "li t0, 0x1800",
            "csrc mstatus, t0",
            ".if {rp2350}",
            "li t0, 0x80",
            "csrs mstatus, t0",
            ".endif",
            "mv sp, a1",
            "mv ra, zero",
            "mv gp, zero",
            "mv tp, zero",
            "mv t0, zero",
            "mv t1, zero",
            "mv t2, zero",
            "mv s0, zero",
            "mv s1, zero",
            "mv a0, zero",
            "mv a1, zero",
            "mv a2, zero",
            "mv a3, zero",
            "mv a4, zero",
            "mv a5, zero",
            "mv a6, zero",
            "mv a7, zero",
            "mv s2, zero",
            "mv s3, zero",
            "mv s4, zero",
            "mv s5, zero",
            "mv s6, zero",
            "mv s7, zero",
            "mv s8, zero",
            "mv s9, zero",
            "mv s10, zero",
            "mv s11, zero",
            "mv t3, zero",
            "mv t4, zero",
            "mv t5, zero",
            "mv t6, zero",
            "mret",
            rp2350 = const cfg!(feature = "platform-rp2350") as usize,
            in("a0") entry,
            in("a1") user_sp,
            options(noreturn)
        )
    };
}

extern "C" {
    fn run_saved_context(context: *const crate::task::Context) -> UserResult;
}

pub(crate) unsafe fn run_saved(context: &crate::task::Context) -> UserResult {
    // SAFETY: The caller selected a validated task context, activated its PMP
    // regions, and installed this hart's trap stack before entering U-mode.
    unsafe { run_saved_context(context) }
}
