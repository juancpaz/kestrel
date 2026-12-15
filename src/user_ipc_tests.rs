use core::arch::global_asm;

global_asm!(
    r#"
    .section .user.text,"ax"
    .balign 4
    .global ipc_send_zero
ipc_send_zero:
    li s0, 0
    j .Lsend_words
    .global ipc_send_one
ipc_send_one:
    li s0, 1
.Lsend_words:
    mv a0, s0
    li a1, 0x111
    li a2, 0x222
    li a3, 0x333
    li a4, 0x444
    li a7, {send}
    ecall
    bnez a0, .Lfail
    j .Lok

    .global ipc_recv_zero
ipc_recv_zero:
    li s0, 0
    j .Lrecv_words
    .global ipc_recv_one
ipc_recv_one:
    li s0, 1
.Lrecv_words:
    li a0, -1
    li a7, {recv}
    ecall
    bne a0, s0, .Lfail
    li t0, 0x111
    bne a1, t0, .Lfail
    li t0, 0x222
    bne a2, t0, .Lfail
    li t0, 0x333
    bne a3, t0, .Lfail
    li t0, 0x444
    bne a4, t0, .Lfail
    j .Lok

    .global ipc_filter_receiver
ipc_filter_receiver:
    li a0, 2
    li a7, {recv}
    ecall
    li t0, 2
    bne a0, t0, .Lfail
    li t0, 0x222
    bne a1, t0, .Lfail
    li a0, -1
    li a7, {recv}
    ecall
    li t0, 1
    bne a0, t0, .Lfail
    li t0, 0x111
    bne a1, t0, .Lfail
    j .Lok

    .global ipc_send_two_marker
ipc_send_two_marker:
    li a0, 0
    li a1, 0x222
    li a7, {send}
    ecall
    bnez a0, .Lfail
    j .Lok

    .global ipc_invalid_calls
ipc_invalid_calls:
    li a0, 0
    li a7, {send}
    ecall
    li t0, -1
    bne a0, t0, .Lfail
    li a0, 3
    li a7, {send}
    ecall
    li t0, -1
    bne a0, t0, .Lfail
    li a0, 0
    li a7, {recv}
    ecall
    li t0, -1
    bne a0, t0, .Lfail
    li a0, -1
    li a7, {recv}
    ecall
    li t0, -2
    bne a0, t0, .Lfail
    j .Lok

    .global ipc_send_wait_peer
ipc_send_wait_peer:
    li a0, 1
    li a7, {send}
    ecall
    li t0, -2
    bne a0, t0, .Lfail
    j .Lok

    .global ipc_recv_wait_peer
ipc_recv_wait_peer:
    li a0, 1
    li a7, {recv}
    ecall
    li t0, -2
    bne a0, t0, .Lfail
    j .Lok

    .global ipc_send_dead_peer
ipc_send_dead_peer:
    li a0, 1
    li a7, {send}
    ecall
    li t0, -2
    bne a0, t0, .Lfail
    j .Lok

    .global ipc_recv_dead_peer
ipc_recv_dead_peer:
    li a0, 1
    li a7, {recv}
    ecall
    li t0, -2
    bne a0, t0, .Lfail
    j .Lok

    .global ipc_deadlock_zero
ipc_deadlock_zero:
    li a0, 1
    li a7, {send}
    ecall
    j .Lfail
    .global ipc_deadlock_one
ipc_deadlock_one:
    li a0, 0
    li a7, {send}
    ecall
    j .Lfail

.Lok:
    li a0, 0
    j .Lexit
.Lfail:
    li a0, 1
.Lexit:
    li a7, {exit}
    ecall
    unimp
"#,
    send = const crate::user::SYS_SEND,
    recv = const crate::user::SYS_RECV,
    exit = const crate::user::SYS_EXIT,
);

extern "C" {
    pub fn ipc_send_zero();
    pub fn ipc_send_one();
    pub fn ipc_recv_zero();
    pub fn ipc_recv_one();
    pub fn ipc_filter_receiver();
    pub fn ipc_send_two_marker();
    pub fn ipc_invalid_calls();
    pub fn ipc_send_wait_peer();
    pub fn ipc_recv_wait_peer();
    pub fn ipc_send_dead_peer();
    pub fn ipc_recv_dead_peer();
    pub fn ipc_deadlock_zero();
    pub fn ipc_deadlock_one();
}
