use core::arch::global_asm;

pub const I2C_OP_PROBE: usize = 1;
pub const I2C_OP_SCAN: usize = 2;
const FIRST_ADDRESS: usize = 0x08;
const LAST_ADDRESS: usize = 0x77;
const PROBE_TIMEOUT_POLLS: usize = 10_000;
pub const I2C_TIMEOUT: usize = 2;
pub const I2C_ABORT: usize = 3;

global_asm!(
    r#"
    .section .user.text,"ax"
    .option push
    .option norelax
    .balign 4
    .global i2c_server_task
i2c_server_task:
    .if {rp2350}
    li s7, {i2c_base}
    .endif
.Li2c_receive:
    li a0, -1
    li a7, {sys_recv}
    ecall
    li t0, {peer_gone}
    beq a0, t0, .Li2c_exit
    li t0, 1
    bne a0, t0, .Li2c_fail
    mv s0, a0
    li t0, {probe}
    beq a1, t0, .Li2c_probe_request
    li t0, {scan}
    beq a1, t0, .Li2c_scan_request
    li a1, {invalid}
    li a2, 0
    li a3, 0
    li a4, 0
    j .Li2c_reply
.Li2c_probe_request:
    mv a0, a2
    jal ra, .Li2c_valid_address
    beqz a0, .Li2c_invalid_address
    mv a0, a2
    jal ra, .Li2c_probe
    mv a1, a0
    li a2, 0
    li a3, 0
    li a4, 0
    j .Li2c_reply
.Li2c_invalid_address:
    li a1, {invalid}
    li a2, 0
    li a3, 0
    li a4, 0
    j .Li2c_reply
.Li2c_scan_request:
    li s2, 0
    li s3, 0
    li s4, 0
    li s5, 0
    li s6, {first_address}
.Li2c_scan_next:
    li t0, {last_address}
    bgtu s6, t0, .Li2c_scan_reply
    mv a0, s6
    jal ra, .Li2c_probe
    li t0, 1
    bgtu a0, t0, .Li2c_scan_error
    bnez a0, .Li2c_scan_advance
    .if {word_bytes} == 8
    srli t0, s6, 6
    andi t1, s6, 63
    .else
    srli t0, s6, 5
    andi t1, s6, 31
    .endif
    li t2, 1
    sll t2, t2, t1
    beqz t0, .Li2c_set_word0
    li t3, 1
    beq t0, t3, .Li2c_set_word1
    li t3, 2
    beq t0, t3, .Li2c_set_word2
    or s5, s5, t2
    j .Li2c_scan_advance
.Li2c_set_word0:
    or s2, s2, t2
    j .Li2c_scan_advance
.Li2c_set_word1:
    or s3, s3, t2
    j .Li2c_scan_advance
.Li2c_set_word2:
    or s4, s4, t2
.Li2c_scan_advance:
    addi s6, s6, 1
    j .Li2c_scan_next
.Li2c_scan_reply:
    mv a1, s2
    mv a2, s3
    mv a3, s4
    mv a4, s5
    j .Li2c_reply
.Li2c_scan_error:
    mv a2, a0
    li a1, 1
    mv a3, s6
    li a4, 0
.Li2c_reply:
    mv a0, s0
    li a7, {sys_send}
    ecall
    bnez a0, .Li2c_fail
    j .Li2c_receive
.Li2c_valid_address:
    li t0, {first_address}
    bltu a0, t0, .Li2c_address_invalid
    li t0, {last_address}
    bgtu a0, t0, .Li2c_address_invalid
    li a0, 1
    ret
.Li2c_address_invalid:
    li a0, 0
    ret
.Li2c_probe:
    .if {rp2350}
    sw zero, 0x6c(s7)
    li t2, {probe_timeout}
.Li2c_disable_wait:
    lw t0, 0x9c(s7)
    andi t0, t0, 1
    beqz t0, .Li2c_disabled
    addi t2, t2, -1
    bnez t2, .Li2c_disable_wait
    j .Li2c_timeout
.Li2c_disabled:
    lw t0, 0x54(s7)
    lw t0, 0x60(s7)
    li t0, 0x63
    sw t0, 0(s7)
    li t0, 40
    sw t0, 0x14(s7)
    li t0, 80
    sw t0, 0x18(s7)
    sw a0, 0x04(s7)
    li t0, 1
    sw t0, 0x6c(s7)
    li t2, {probe_timeout}
.Li2c_enable_wait:
    lw t0, 0x9c(s7)
    andi t0, t0, 1
    bnez t0, .Li2c_enabled
    addi t2, t2, -1
    bnez t2, .Li2c_enable_wait
    j .Li2c_timeout
.Li2c_enabled:
    li t0, 0x300
    sw t0, 0x10(s7)
    li t2, {probe_timeout}
    li t3, 0
.Li2c_probe_wait:
    lw t0, 0x34(s7)
    andi t0, t0, 0x40
    bnez t0, .Li2c_probe_abort
    bnez t3, .Li2c_check_stop
    lw t0, 0x70(s7)
    andi t0, t0, 0x08
    beqz t0, .Li2c_probe_again
    lw t0, 0x10(s7)
    li t3, 1
.Li2c_check_stop:
    lw t0, 0x34(s7)
    andi t0, t0, 0x200
    bnez t0, .Li2c_probe_ack
.Li2c_probe_again:
    addi t2, t2, -1
    bnez t2, .Li2c_probe_wait
.Li2c_timeout:
    sw zero, 0x6c(s7)
    li a0, {timeout}
    ret
.Li2c_probe_abort:
    lw t1, 0x80(s7)
    lw t0, 0x54(s7)
    li t0, 0x1ffff
    and t1, t1, t0
    li t0, 1
    bne t1, t0, .Li2c_abort
    li a0, 1
    ret
.Li2c_abort:
    li a0, {abort}
    ret
.Li2c_probe_ack:
    li a0, 0
    ret
    .else
    .if {test}
    li t0, 0x2a
    beq a0, t0, .Li2c_test_timeout
    li t0, 0x2b
    beq a0, t0, .Li2c_test_abort
    .endif
    li t0, 0x3c
    beq a0, t0, .Li2c_probe_ack
    li t0, 0x68
    beq a0, t0, .Li2c_probe_ack
    li a0, 1
    ret
.Li2c_probe_ack:
    li a0, 0
    ret
    .if {test}
.Li2c_test_timeout:
    li a0, {timeout}
    ret
.Li2c_test_abort:
    li a0, {abort}
    ret
    .endif
    .endif
.Li2c_exit:
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp
.Li2c_fail:
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp

    .global i2c_unauthorized_sender
i2c_unauthorized_sender:
    li a0, 0
    li a1, {scan}
    li a7, {sys_send}
    ecall
    li t0, {peer_gone}
    bne a0, t0, .Li2c_fail
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp
    .if {test}
    .global i2c_error_test_client
i2c_error_test_client:
    li a0, 0
    li a1, {scan}
    li a7, {sys_send}
    ecall
    bnez a0, .Li2c_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Li2c_fail
    li t0, 1
    bne a1, t0, .Li2c_fail
    li t0, {timeout}
    bne a2, t0, .Li2c_fail
    li t0, 0x2a
    bne a3, t0, .Li2c_fail
    li a0, 0
    li a1, {probe}
    li a2, 0x2b
    li a7, {sys_send}
    ecall
    bnez a0, .Li2c_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Li2c_fail
    li t0, {abort}
    bne a1, t0, .Li2c_fail
    li a0, 0
    li a1, {probe}
    li a2, 0x3c
    li a7, {sys_send}
    ecall
    bnez a0, .Li2c_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Li2c_fail
    bnez a1, .Li2c_fail
    li s1, 0x07
.Li2c_test_reserved:
    li a0, 0
    li a1, {probe}
    mv a2, s1
    li a7, {sys_send}
    ecall
    bnez a0, .Li2c_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Li2c_fail
    li t0, {invalid}
    bne a1, t0, .Li2c_fail
    li t0, 0x07
    bne s1, t0, .Li2c_test_nack
    li s1, 0x78
    j .Li2c_test_reserved
.Li2c_test_nack:
    li a0, 0
    li a1, {probe}
    li a2, 0x08
    li a7, {sys_send}
    ecall
    bnez a0, .Li2c_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Li2c_fail
    li t0, 1
    bne a1, t0, .Li2c_fail
    j .Li2c_exit
    .endif
    .option pop
"#,
    sys_recv = const crate::user::SYS_RECV,
    sys_send = const crate::user::SYS_SEND,
    sys_exit = const crate::user::SYS_EXIT,
    probe = const I2C_OP_PROBE,
    scan = const I2C_OP_SCAN,
    first_address = const FIRST_ADDRESS,
    last_address = const LAST_ADDRESS,
    probe_timeout = const PROBE_TIMEOUT_POLLS,
    timeout = const I2C_TIMEOUT,
    abort = const I2C_ABORT,
    i2c_base = const crate::task::MmioRegion::I2C.start,
    rp2350 = const cfg!(feature = "platform-rp2350") as usize,
    test = const cfg!(test) as usize,
    word_bytes = const core::mem::size_of::<usize>(),
    peer_gone = const crate::ipc::PEER_GONE,
    invalid = const crate::ipc::INVALID,
);

extern "C" {
    pub fn i2c_server_task();
    #[cfg(test)]
    pub fn i2c_unauthorized_sender();
    #[cfg(test)]
    pub fn i2c_error_test_client();
}
