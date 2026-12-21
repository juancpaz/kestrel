use core::arch::global_asm;

pub const CMD_GPIO_SET_HIGH: usize = 1;
pub const CMD_GPIO_SET_LOW: usize = 2;
pub const CMD_GPIO_TOGGLE: usize = 3;
pub const CMD_GPIO_GET_STATE: usize = 4;
pub const CMD_WORKER_BLINK: usize = 1;
pub const CMD_WORKER_STOP: usize = 2;
pub const CMD_WORKER_SPIN: usize = 3;
pub const CMD_WORKER_BENCH: usize = 4;
pub const CMD_WORKER_STRESS: usize = 5;
pub const BLINK_POLL_MS: usize = 10;

global_asm!(
    r#"
    .section .user.text,"ax"
    .option push
    .option norelax
    .balign 4
    .global gpio_server_task
gpio_server_task:
    li s1, 0
    .if {rp2350}
    li s2, {sio_base}
    .endif
.Lgpio_receive:
    li a0, -1
    li a7, {sys_recv}
    ecall
    li t0, -2
    beq a0, t0, .Lgpio_exit
    li t0, 1
    beq a0, t0, .Lgpio_authorized
    li t0, 2
    bne a0, t0, .Lgpio_fail
.Lgpio_authorized:
    mv s0, a0
    li s3, 0
    li t0, 2
    bne s0, t0, .Lgpio_shell_request
    li t0, {toggle}
    bne a1, t0, .Lgpio_invalid_request
.Lgpio_shell_request:
    li t0, {set_high}
    beq a1, t0, .Lgpio_high
    li t0, {set_low}
    beq a1, t0, .Lgpio_low
    li t0, {toggle}
    beq a1, t0, .Lgpio_toggle
    li t0, {get_state}
    beq a1, t0, .Lgpio_reply
    li s3, -1
    j .Lgpio_reply
.Lgpio_high:
    li s1, 1
    .if {rp2350}
    li t0, {gpio_mask}
    sw t0, 0x18(s2)
    .endif
    j .Lgpio_reply
.Lgpio_low:
    li s1, 0
    .if {rp2350}
    li t0, {gpio_mask}
    sw t0, 0x20(s2)
    .endif
    j .Lgpio_reply
.Lgpio_toggle:
    xori s1, s1, 1
    .if {rp2350}
    li t0, {gpio_mask}
    sw t0, 0x28(s2)
    .endif
.Lgpio_reply:
    mv a0, s0
    mv a1, s3
    mv a2, s1
    li a7, {sys_send}
    ecall
    bnez a0, .Lgpio_fail
    j .Lgpio_receive
.Lgpio_invalid_request:
    li s3, -1
    j .Lgpio_reply
.Lgpio_exit:
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp
.Lgpio_fail:
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp
    .option pop
"#,
    sys_recv = const crate::user::SYS_RECV,
    sys_send = const crate::user::SYS_SEND,
    sys_exit = const crate::user::SYS_EXIT,
    set_high = const CMD_GPIO_SET_HIGH,
    set_low = const CMD_GPIO_SET_LOW,
    toggle = const CMD_GPIO_TOGGLE,
    get_state = const CMD_GPIO_GET_STATE,
    gpio_mask = const 1usize << 25,
    sio_base = const crate::task::MmioRegion::GPIO.start,
    rp2350 = const cfg!(feature = "platform-rp2350") as usize,
);

global_asm!(
    r#"
    .section .user.text,"ax"
    .option push
    .option norelax
    .balign 4
    .global demo_worker_task
demo_worker_task:
    li s1, 0
    li s2, 0
    li s3, 0
.Lworker_receive:
    beqz s1, .Lworker_wait
    li a0, 1
    li a1, {poll_ms}
    li a7, {sys_recv_timeout}
    ecall
    li t0, {timed_out}
    beq a0, t0, .Lworker_timeout
    j .Lworker_validate_message
.Lworker_wait:
    li a0, 1
    li a7, {sys_recv}
    ecall
    li t0, -2
    beq a0, t0, .Lworker_exit
.Lworker_validate_message:
    li t0, 1
    bne a0, t0, .Lworker_fail
    mv s4, a0
    li t0, {blink}
    beq a1, t0, .Lworker_blink
    li t0, {stop}
    beq a1, t0, .Lworker_stop
    li t0, {spin}
    beq a1, t0, .Lworker_spin
    li t0, {bench}
    beq a1, t0, .Lworker_exchange
    li t0, {stress}
    beq a1, t0, .Lworker_exchange
    li a1, -1
    li a2, 0
    j .Lworker_reply
.Lworker_blink:
    li t0, 50
    bltu a2, t0, .Lworker_bad_interval
    li t0, 5000
    bltu t0, a2, .Lworker_bad_interval
    mv s2, a2
    li s3, 0
    li s1, 1
    li a1, 0
    li a2, 1
    j .Lworker_reply
.Lworker_bad_interval:
    li a1, -1
    li a2, 0
    j .Lworker_reply
.Lworker_stop:
    li s1, 0
    li s2, 0
    li s3, 0
    li a1, 0
    li a2, 0
.Lworker_reply:
    mv a0, s4
    li a7, {sys_send}
    ecall
    bnez a0, .Lworker_fail
    j .Lworker_receive
.Lworker_spin:
    mv a0, s4
    li a1, 0
    li a2, 0
    li a7, {sys_send}
    ecall
    bnez a0, .Lworker_fail
    li t0, {spin_iterations}
.Lworker_spin_loop:
    addi t0, t0, -1
    bnez t0, .Lworker_spin_loop
    j .Lworker_receive
.Lworker_exchange:
    mv s7, a1
    mv s8, a2
    bnez s8, .Lworker_exchange_check
    li s5, 0
    li s6, 0
.Lworker_exchange_check:
    beq s8, s5, .Lworker_exchange_count
    addi s6, s6, 1
.Lworker_exchange_count:
    addi s5, s5, 1
    li t0, {stress}
    bne s7, t0, .Lworker_exchange_reply
    li t0, 4096
.Lworker_exchange_work:
    addi t0, t0, -1
    bnez t0, .Lworker_exchange_work
    li a7, {sys_yield}
    ecall
.Lworker_exchange_reply:
    mv a0, s4
    mv a1, s7
    mv a2, s8
    mv a3, s5
    mv a4, s6
    li a5, 500
    li a7, {sys_send_timeout}
    ecall
    beqz a0, .Lworker_receive
    li t0, {timed_out}
    beq a0, t0, .Lworker_receive
    j .Lworker_fail
.Lworker_timeout:
    addi s3, s3, {poll_ms}
    bltu s3, s2, .Lworker_receive
    sub s3, s3, s2
    li a0, 2
    li a1, {gpio_toggle}
    li a7, {sys_send}
    ecall
    bnez a0, .Lworker_fail
    li a0, 2
    li a7, {sys_recv}
    ecall
    li t0, 2
    bne a0, t0, .Lworker_fail
    bnez a1, .Lworker_fail
    j .Lworker_receive
.Lworker_exit:
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp
.Lworker_fail:
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp
    .option pop
"#,
    sys_recv = const crate::user::SYS_RECV,
    sys_recv_timeout = const crate::user::SYS_RECV_TIMEOUT,
    sys_send_timeout = const crate::user::SYS_SEND_TIMEOUT,
    sys_yield = const crate::user::SYS_YIELD,
    sys_send = const crate::user::SYS_SEND,
    sys_exit = const crate::user::SYS_EXIT,
    timed_out = const crate::ipc::TIMED_OUT,
    blink = const CMD_WORKER_BLINK,
    stop = const CMD_WORKER_STOP,
    spin = const CMD_WORKER_SPIN,
    bench = const CMD_WORKER_BENCH,
    stress = const CMD_WORKER_STRESS,
    poll_ms = const BLINK_POLL_MS,
    spin_iterations = const 40_000_000usize,
    gpio_toggle = const CMD_GPIO_TOGGLE,
);

#[cfg(test)]
global_asm!(
    r#"
    .section .user.text,"ax"
    .option push
    .option norelax
    .balign 4
    .global gpio_unauthorized_sender
gpio_unauthorized_sender:
    li a0, 0
    li a1, {set_high}
    li a7, {sys_send}
    ecall
    li t0, {permission_denied}
    bne a0, t0, .Lgpio_test_fail
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp
.global gpio_mmio_write_probe
gpio_mmio_write_probe:
    li t0, {sio_base}
    li t1, {gpio_mask}
    sw t1, 0x18(t0)
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp
.Lgpio_test_fail:
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp
    .option pop
"#,
    sys_send = const crate::user::SYS_SEND,
    sys_exit = const crate::user::SYS_EXIT,
    set_high = const CMD_GPIO_SET_HIGH,
    permission_denied = const crate::ipc::ERR_PERMISSION_DENIED,
    sio_base = const crate::task::MmioRegion::GPIO.start,
    gpio_mask = const 1usize << 25,
);

extern "C" {
    pub fn gpio_server_task();
    #[cfg_attr(test, allow(dead_code))]
    pub fn demo_worker_task();
    #[cfg(test)]
    pub fn gpio_unauthorized_sender();
    #[cfg(test)]
    pub fn gpio_mmio_write_probe();
}
