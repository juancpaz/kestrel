use crate::platform::{Platform, PlatformHal};
use core::arch::global_asm;

// Clients send a command in a1 and then receive a reply from the server.
// WRITE uses a2 as up to one register of little-endian bytes and a3 as their length.
// Replies use a1 as status (0 success, -1 invalid request, -2 RX overrun)
// and a2 as byte count or RX byte. STOP fails while readers are pending.
// The server reserves 64 bytes for RX and four bytes for waiting sender handles.
pub const CMD_UART_WRITE: usize = 1;
pub const CMD_UART_READ: usize = 2;
const CMD_UART_STOP: usize = 3;
pub const CMD_UART_POLL_READ: usize = 4;
#[cfg(test)]
pub const MESSAGE: &[u8] = b"Kestrel online\n";

global_asm!(
    r#"
    .section .user.text,"ax"
    .option push
    .option norelax
    .balign 4
    .global uart_server_task
uart_server_task:
    li s0, {uart_base}
    li s1, 0
    addi sp, sp, -80
    mv s2, sp
    li s3, 0
    li s4, 0
    li s5, 0
    li s8, 0
    li s10, 0
    li s11, 0
    .if {rp2350}
    li t0, 0x50
    sw t0, 0x38(s0)
    .else
    li t0, 1
    sb t0, 1(s0)
    .endif
.Lserver_wait:
    li a0, -1
    li a1, 4
    li a7, {sys_recv_or_notify}
    ecall
    li t0, -1
    beq a0, t0, .Lserver_notify
    li t0, -2
    beq a0, t0, .Lserver_exit
    li t0, {max_caps}
    bgeu a0, t0, .Lserver_fail
    mv s6, a0
    li s9, 0
    li t0, {cmd_write}
    beq a1, t0, .Lserver_write
    li t0, {cmd_read}
    beq a1, t0, .Lserver_read
    li t0, {cmd_poll_read}
    beq a1, t0, .Lserver_poll_read
    li t0, {cmd_stop}
    beq a1, t0, .Lserver_stop
    li s9, -1
    li s7, 0
    jal ra, .Lserver_reply
    j .Lserver_check_reply
.Lserver_write:
    beqz a3, .Lserver_invalid_write
    li t0, {word_bytes}
    bgtu a3, t0, .Lserver_invalid_write
    mv s7, a3
    mv t3, a2
    mv t4, a3
.Lserver_write_byte:
    .if {rp2350}
    lw t1, 0x18(s0)
    andi t1, t1, 0x20
    bnez t1, .Lserver_write_byte
    sw t3, 0(s0)
    .else
    lbu t1, 5(s0)
    andi t2, t1, 2
    beqz t2, .Lserver_write_ready
    li s11, 1
.Lserver_write_ready:
    andi t1, t1, 32
    beqz t1, .Lserver_write_byte
    sb t3, 0(s0)
    .endif
    srli t3, t3, 8
    addi s1, s1, 1
    addi t4, t4, -1
    bnez t4, .Lserver_write_byte
    jal ra, .Lserver_reply
.Lserver_check_reply:
    beqz a0, .Lserver_wait
    li t0, -2
    beq a0, t0, .Lserver_wait
    j .Lserver_fail
.Lserver_invalid_write:
    li s9, -1
    li s7, 0
    jal ra, .Lserver_reply
    j .Lserver_check_reply
.Lserver_stop:
    bnez s8, .Lserver_invalid_write
    li s7, 0
    jal ra, .Lserver_reply
    beqz a0, .Lserver_exit
    j .Lserver_check_reply
.Lserver_read:
    li t0, 1
    sll t0, t0, s6
    and t1, s5, t0
    bnez t1, .Lserver_fail
    or s5, s5, t0
    add t1, s10, s8
    andi t1, t1, 3
    add t1, s2, t1
    sb s6, 64(t1)
    addi s8, s8, 1
    j .Lserver_dispatch
.Lserver_poll_read:
    bnez s11, .Lserver_poll_overrun
    beqz s4, .Lserver_poll_empty
    add t0, s2, s3
    lbu s7, 0(t0)
    li s9, 0
    jal ra, .Lserver_reply
    bnez a0, .Lserver_check_reply
    addi s3, s3, 1
    andi s3, s3, 63
    addi s4, s4, -1
    j .Lserver_wait
.Lserver_poll_empty:
    li s7, 0
    li s9, 0
    jal ra, .Lserver_reply
    j .Lserver_check_reply
.Lserver_poll_overrun:
    li s7, 0
    li s9, -2
    li s11, 0
    jal ra, .Lserver_reply
    j .Lserver_check_reply
.Lserver_notify:
    li t0, {uart_mask}
    .if {uart_mask_high}
    and t0, a2, t0
    .else
    and t0, a1, t0
    .endif
    beqz t0, .Lserver_fail
.Lserver_drain:
    .if {rp2350}
    lw t0, 4(s0)
    andi t0, t0, 8
    beqz t0, .Lserver_check_data
    li s11, 1
    sw zero, 4(s0)
.Lserver_check_data:
    lw t0, 0x18(s0)
    andi t0, t0, 16
    bnez t0, .Lserver_ack
    .else
    lbu t0, 5(s0)
    andi t1, t0, 2
    beqz t1, .Lserver_check_data
    li s11, 1
.Lserver_check_data:
    andi t0, t0, 1
    beqz t0, .Lserver_ack
    .endif
    li t0, 64
    beq s4, t0, .Lserver_overflow
    lbu t1, 0(s0)
    add t0, s3, s4
    andi t0, t0, 63
    add t0, s2, t0
    sb t1, 0(t0)
    addi s4, s4, 1
    j .Lserver_drain
.Lserver_overflow:
    lbu t0, 0(s0)
    li s11, 1
    j .Lserver_drain
.Lserver_ack:
    .if {rp2350}
    li t0, 0x7ff
    sw t0, 0x44(s0)
    .endif
    li a0, 4
    li a7, {sys_ack_irq}
    ecall
    bnez a0, .Lserver_fail
.Lserver_dispatch:
    beqz s8, .Lserver_wait
    bnez s11, .Lserver_select_reader
    beqz s4, .Lserver_wait
.Lserver_select_reader:
    add t0, s2, s10
    lbu s6, 64(t0)
    addi s10, s10, 1
    andi s10, s10, 3
    addi s8, s8, -1
    li t0, 1
    sll t0, t0, s6
    not t0, t0
    and s5, s5, t0
    bnez s11, .Lserver_reply_overrun
    add t0, s2, s3
    lbu s7, 0(t0)
    li s9, 0
    j .Lserver_send_read
.Lserver_reply_overrun:
    li s7, 0
    li s9, -2
.Lserver_send_read:
    jal ra, .Lserver_reply
    beqz a0, .Lserver_read_delivered
    li t0, -2
    beq a0, t0, .Lserver_dispatch
    j .Lserver_fail
.Lserver_read_delivered:
    beqz s9, .Lserver_consume
    li s11, 0
    j .Lserver_dispatch
.Lserver_consume:
    addi s3, s3, 1
    andi s3, s3, 63
    addi s4, s4, -1
    j .Lserver_dispatch
.Lserver_reply:
    mv a0, s6
    mv a1, s9
    mv a2, s7
    li a7, {sys_send}
    ecall
    ret
.Lserver_exit:
    .if {rp2350}
    sw zero, 0x38(s0)
    .else
    sb zero, 1(s0)
    .endif
    mv a0, s1
    li a7, {sys_exit}
    ecall
    unimp
.Lserver_fail:
    .if {rp2350}
    sw zero, 0x38(s0)
    .else
    sb zero, 1(s0)
    .endif
    li a0, -1
    li a7, {sys_exit}
    ecall
    unimp

    .global client_task
client_task:
    la s0, .Lipc_message
.Lclient_write:
    lbu a2, 0(s0)
    beqz a2, .Lclient_done
    li a0, 0
    li a1, {cmd_write}
    li a3, 1
    li a4, 0
    li a7, {sys_send}
    ecall
    bnez a0, .Lclient_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Lclient_fail
    bnez a1, .Lclient_fail
    li t0, 1
    bne a2, t0, .Lclient_fail
    addi s0, s0, 1
    j .Lclient_write
.Lclient_done:
    li a0, 0
    li a1, {cmd_stop}
    li a7, {sys_send}
    ecall
    bnez a0, .Lclient_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Lclient_fail
    bnez a1, .Lclient_fail
    li a0, 0
    li a7, {sys_exit}
    ecall
    unimp
.Lclient_fail:
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp
.Lipc_message:
    .asciz "Kestrel online\n"
    .option pop
"#,
    sys_recv_or_notify = const crate::user::SYS_RECV_OR_NOTIFY,
    sys_recv = const crate::user::SYS_RECV,
    sys_ack_irq = const crate::user::SYS_ACK_IRQ,
    sys_send = const crate::user::SYS_SEND,
    sys_exit = const crate::user::SYS_EXIT,
    cmd_write = const CMD_UART_WRITE,
    cmd_read = const CMD_UART_READ,
    cmd_poll_read = const CMD_UART_POLL_READ,
    cmd_stop = const CMD_UART_STOP,
    uart_base = const Platform::UART_BASE,
    uart_mask = const (1u64 << (Platform::UART_IRQ % usize::BITS)) as usize,
    uart_mask_high = const (Platform::UART_IRQ >= usize::BITS) as usize,
    word_bytes = const core::mem::size_of::<usize>(),
    max_caps = const crate::cap::MAX_CAPS_PER_TASK,
    rp2350 = const cfg!(feature = "platform-rp2350") as usize,
);

#[cfg(test)]
global_asm!(
    r#"
    .section .user.text,"ax"
    .balign 4
    .global client_uart_probe
client_uart_probe:
    li a0, 0
    li a1, {cmd_write}
    li a2, 'P'
    li a3, 1
    li a7, {sys_send}
    ecall
    bnez a0, 1f
    li t0, {uart_base}
    lbu t1, 0(t0)
1:
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp

    .global client_uart_write_probe
client_uart_write_probe:
    li a0, 0
    li a1, {cmd_write}
    li a2, 'Q'
    li a3, 1
    li a7, {sys_send}
    ecall
    bnez a0, 1f
    li t0, {uart_base}
    sb zero, 0(t0)
1:
    li a0, 1
    li a7, {sys_exit}
    ecall
    unimp

    .global user_retired_write_syscall
user_retired_write_syscall:
    li a0, 'X'
    li a7, 1
    ecall
    unimp

    .global user_execute_uart
user_execute_uart:
    li t0, {uart_base}
    jr t0

    .global uart_irq_driver_test
uart_irq_driver_test:
    li s0, {uart_base}
    li t0, 16
    sb t0, 4(s0)
    li t0, 1
    sb t0, 1(s0)
    li a0, 4
    li a7, {sys_wait_notify}
    ecall
    li t0, {uart_mask}
    bne a0, t0, .Lirq_fail
    lbu t0, 0(s0)
    li t1, 'R'
    bne t0, t1, .Lirq_fail
    li a0, 4
    li a7, {sys_ack_irq}
    ecall
    bnez a0, .Lirq_fail
    li t0, 'S'
    sb t0, 0(s0)
    li t0, 500000
.Lirq_delay:
    addi t0, t0, -1
    bnez t0, .Lirq_delay
    li a0, 4
    li a7, {sys_wait_notify}
    ecall
    li t0, {uart_mask}
    bne a0, t0, .Lirq_fail
    lbu t0, 0(s0)
    li t1, 'S'
    bne t0, t1, .Lirq_fail
    li a0, 4
    li a7, {sys_ack_irq}
    ecall
    bnez a0, .Lirq_fail
    li a0, 4
    li a7, {sys_ack_irq}
    ecall
    li t0, -1
    bne a0, t0, .Lirq_fail
    sb zero, 1(s0)
    sb zero, 4(s0)
    li a0, 1
    li a1, 42
    li a7, {sys_send}
    ecall
    bnez a0, .Lirq_fail
    li a0, 0
    j .Lirq_exit
.Lirq_fail:
    sb zero, 1(s0)
    sb zero, 4(s0)
    li a0, 1
.Lirq_exit:
    li a7, {sys_exit}
    ecall
    unimp

    .global uart_filtered_irq_test
uart_filtered_irq_test:
    li s0, {uart_base}
    li t0, 16
    sb t0, 4(s0)
    li t0, 1
    sb t0, 1(s0)
    li a0, 2
    li a1, 4
    li a7, {sys_recv_or_notify}
    ecall
    li t0, -1
    bne a0, t0, .Lirq_fail
    li t0, {uart_mask}
    bne a1, t0, .Lirq_fail
    lbu t0, 0(s0)
    li t1, 'R'
    bne t0, t1, .Lirq_fail
    li a0, 4
    li a7, {sys_ack_irq}
    ecall
    bnez a0, .Lirq_fail
    sb zero, 1(s0)
    sb zero, 4(s0)
    li a0, 1
    li a7, {sys_recv}
    ecall
    li t0, 1
    bne a0, t0, .Lirq_fail
    li t0, 0x111
    bne a1, t0, .Lirq_fail
    li a0, 2
    li a1, 42
    li a7, {sys_send}
    ecall
    bnez a0, .Lirq_fail
    li a0, 0
    j .Lirq_exit

    .global uart_irq_nonowner_test
uart_irq_nonowner_test:
    li s0, 0
    j .Lnonowner_start
    .global uart_irq_nonowner_busy_test
uart_irq_nonowner_busy_test:
    li s0, 1
.Lnonowner_start:
    li a0, 4
    li a7, {sys_ack_irq}
    ecall
    li t0, -1
    bne a0, t0, .Lnonowner_fail
    beqz s0, .Lnonowner_receive
    li t0, 150000000
.Lnonowner_delay:
    addi t0, t0, -1
    bnez t0, .Lnonowner_delay
.Lnonowner_receive:
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Lnonowner_fail
    li t0, 42
    bne a1, t0, .Lnonowner_fail
    li a0, 0
    j .Lnonowner_exit
.Lnonowner_fail:
    li a0, 1
.Lnonowner_exit:
    li a7, {sys_exit}
    ecall
    unimp

    .global uart_rx_server_client_test
uart_rx_server_client_test:
    li a0, 0
    li a1, {cmd_read}
    li a7, {sys_send}
    ecall
    bnez a0, .Lnonowner_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Lnonowner_fail
    bnez a1, .Lnonowner_fail
    li t0, 'R'
    bne a2, t0, .Lnonowner_fail
    jal ra, .Ltest_stop
    li a0, 0
    j .Lnonowner_exit

    .global uart_ring_client_test
uart_ring_client_test:
    li s0, 0
.Lring_fill:
    mv a2, s0
    jal ra, .Lring_write
    addi s0, s0, 1
    li t0, 64
    bltu s0, t0, .Lring_fill
    li s0, 0
.Lring_first_read:
    jal ra, .Lring_read
    bne a2, s0, .Lnonowner_fail
    addi s0, s0, 1
    li t0, 32
    bltu s0, t0, .Lring_first_read
    li s0, 64
.Lring_wrap:
    mv a2, s0
    jal ra, .Lring_write
    addi s0, s0, 1
    li t0, 96
    bltu s0, t0, .Lring_wrap
    li s0, 32
.Lring_final_read:
    jal ra, .Lring_read
    bne a2, s0, .Lnonowner_fail
    addi s0, s0, 1
    li t0, 96
    bltu s0, t0, .Lring_final_read
    jal ra, .Ltest_stop
    li a0, 0
    j .Lnonowner_exit
.Lring_write:
    li a0, 0
    li a1, {cmd_write}
    li a3, 1
    li a7, {sys_send}
    ecall
    bnez a0, .Lnonowner_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Lnonowner_fail
    bnez a1, .Lnonowner_fail
    li t0, 1
    bne a2, t0, .Lnonowner_fail
    ret
.Lring_read:
    li a0, 0
    li a1, {cmd_read}
    li a7, {sys_send}
    ecall
    bnez a0, .Lnonowner_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Lnonowner_fail
    bnez a1, .Lnonowner_fail
    ret

    .global uart_overflow_client_test
uart_overflow_client_test:
    li s0, 0
.Loverflow_fill:
    mv a2, s0
    jal ra, .Lring_write
    addi s0, s0, 1
    li t0, 65
    bltu s0, t0, .Loverflow_fill
    li a0, 0
    li a1, {cmd_read}
    li a7, {sys_send}
    ecall
    bnez a0, .Lnonowner_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Lnonowner_fail
    li t0, -2
    bne a1, t0, .Lnonowner_fail
    li s0, 0
.Loverflow_read:
    jal ra, .Lring_read
    bne a2, s0, .Lnonowner_fail
    addi s0, s0, 1
    li t0, 64
    bltu s0, t0, .Loverflow_read
    jal ra, .Ltest_stop
    li a0, 0
    j .Lnonowner_exit

    .global uart_interleaved_reader_test
uart_interleaved_reader_test:
    jal ra, .Lring_read
    li t0, 'W'
    bne a2, t0, .Lnonowner_fail
    li a0, 0
    j .Lnonowner_exit

    .global uart_interleaved_stop_reader_test
uart_interleaved_stop_reader_test:
    jal ra, .Lring_read
    li t0, 'W'
    bne a2, t0, .Lnonowner_fail
    jal ra, .Ltest_stop
    li a0, 0
    j .Lnonowner_exit

    .global uart_interleaved_writer_test
uart_interleaved_writer_test:
    li a2, 'W'
    jal ra, .Lring_write
    li a0, 0
    j .Lnonowner_exit

    .global uart_second_reader_test
uart_second_reader_test:
    jal ra, .Lring_read
    li t0, 'X'
    bne a2, t0, .Lnonowner_fail
    jal ra, .Ltest_stop
    li a0, 0
    j .Lnonowner_exit

    .global uart_two_bytes_writer_test
uart_two_bytes_writer_test:
    li a2, 'W'
    jal ra, .Lring_write
    li a2, 'X'
    jal ra, .Lring_write
    li a0, 0
    j .Lnonowner_exit

    .global uart_packed_client_test
uart_packed_client_test:
    li a0, 0
    li a1, {cmd_write}
    li a2, {packed_bytes}
    li a3, {word_bytes}
    li a7, {sys_send}
    ecall
    bnez a0, .Lnonowner_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Lnonowner_fail
    bnez a1, .Lnonowner_fail
    li t0, {word_bytes}
    bne a2, t0, .Lnonowner_fail
    li s0, 0
.Linvalid_length:
    li a0, 0
    li a1, {cmd_write}
    li a2, 0
    mv a3, s0
    li a7, {sys_send}
    ecall
    bnez a0, .Lnonowner_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Lnonowner_fail
    li t0, -1
    bne a1, t0, .Lnonowner_fail
    li t0, {invalid_length}
    beq s0, t0, .Lpacked_done
    li s0, {invalid_length}
    j .Linvalid_length
.Lpacked_done:
    jal ra, .Ltest_stop
    li a0, 0
    j .Lnonowner_exit

.Ltest_stop:
    li a0, 0
    li a1, {cmd_stop}
    li a7, {sys_send}
    ecall
    bnez a0, .Lnonowner_fail
    li a0, 0
    li a7, {sys_recv}
    ecall
    bnez a0, .Lnonowner_fail
    bnez a1, .Lnonowner_fail
    ret

    .global uart_probe_supervisor_test
uart_probe_supervisor_test:
    li a0, 1
    li a7, {sys_recv}
    ecall
    li t0, -2
    bne a0, t0, .Lnonowner_fail
    jal ra, .Ltest_stop
    li a0, 0
    j .Lnonowner_exit
"#,
    sys_send = const crate::user::SYS_SEND,
    sys_recv = const crate::user::SYS_RECV,
    sys_recv_or_notify = const crate::user::SYS_RECV_OR_NOTIFY,
    sys_wait_notify = const crate::user::SYS_WAIT_NOTIFY,
    sys_ack_irq = const crate::user::SYS_ACK_IRQ,
    sys_exit = const crate::user::SYS_EXIT,
    cmd_write = const CMD_UART_WRITE,
    cmd_read = const CMD_UART_READ,
    cmd_stop = const CMD_UART_STOP,
    uart_base = const Platform::UART_BASE,
    uart_mask = const (1u64 << (Platform::UART_IRQ % usize::BITS)) as usize,
    packed_bytes = const 0x4847464544434241u64 as usize,
    word_bytes = const core::mem::size_of::<usize>(),
    invalid_length = const core::mem::size_of::<usize>() + 1,
);

extern "C" {
    pub fn uart_server_task();
    #[cfg(test)]
    pub fn client_task();
    #[cfg(test)]
    pub fn client_uart_probe();
    #[cfg(test)]
    pub fn client_uart_write_probe();
    #[cfg(test)]
    pub fn user_retired_write_syscall();
    #[cfg(test)]
    pub fn user_execute_uart();
    #[cfg(test)]
    pub fn uart_irq_driver_test();
    #[cfg(test)]
    pub fn uart_irq_nonowner_test();
    #[cfg(test)]
    pub fn uart_irq_nonowner_busy_test();
    #[cfg(test)]
    pub fn uart_filtered_irq_test();
    #[cfg(test)]
    pub fn uart_rx_server_client_test();
    #[cfg(test)]
    pub fn uart_ring_client_test();
    #[cfg(test)]
    pub fn uart_packed_client_test();
    #[cfg(test)]
    pub fn uart_overflow_client_test();
    #[cfg(test)]
    pub fn uart_interleaved_reader_test();
    #[cfg(test)]
    pub fn uart_interleaved_stop_reader_test();
    #[cfg(test)]
    pub fn uart_interleaved_writer_test();
    #[cfg(test)]
    pub fn uart_second_reader_test();
    #[cfg(test)]
    pub fn uart_two_bytes_writer_test();
    #[cfg(test)]
    pub fn uart_probe_supervisor_test();
}
