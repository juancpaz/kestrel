use core::arch::global_asm;

pub const CMD_GPIO_SET_HIGH: usize = 1;
pub const CMD_GPIO_SET_LOW: usize = 2;
pub const CMD_GPIO_TOGGLE: usize = 3;
pub const CMD_GPIO_GET_STATE: usize = 4;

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
    li a0, 1
    li a7, {sys_recv}
    ecall
    li t0, -2
    beq a0, t0, .Lgpio_exit
    li t0, 1
    bne a0, t0, .Lgpio_fail
    mv s0, a0
    li s3, 0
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
    sw t0, 0x14(s2)
    .endif
    j .Lgpio_reply
.Lgpio_low:
    li s1, 0
    .if {rp2350}
    li t0, {gpio_mask}
    sw t0, 0x18(s2)
    .endif
    j .Lgpio_reply
.Lgpio_toggle:
    xori s1, s1, 1
    .if {rp2350}
    li t0, {gpio_mask}
    sw t0, 0x1c(s2)
    .endif
.Lgpio_reply:
    mv a0, s0
    mv a1, s3
    mv a2, s1
    li a7, {sys_send}
    ecall
    bnez a0, .Lgpio_fail
    j .Lgpio_receive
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
    sw t1, 0x14(t0)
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
    #[cfg(test)]
    pub fn gpio_unauthorized_sender();
    #[cfg(test)]
    pub fn gpio_mmio_write_probe();
}
