xlen_global_asm!(
    r#"
    .section .user.text,"ax"
    .option push
    .option norelax
    .balign 4
    .global shell_task
shell_task:
    addi sp, sp, -160
    mv s0, sp
    addi s2, sp, 64
    li s1, 0
    li s3, 0
    li s6, 0
.Lsh_prompt:
    la a0, .Lsh_prompt_text
    jal ra, .Lsh_puts
.Lsh_read:
    li a0, 0
    li a1, {read}
    li a7, {send}
    ecall
    bnez a0, .Lsh_fail
    li a0, 0
    li a7, {recv}
    ecall
    bnez a0, .Lsh_fail
    beqz a1, .Lsh_received
    li t0, -2
    bne a1, t0, .Lsh_fail
    la a0, .Lsh_overrun
    jal ra, .Lsh_puts
    li s1, 0
    li s6, 0
    li s3, 0
    j .Lsh_prompt
.Lsh_received:
    mv t0, a2
    li t1, 10
    bne t0, t1, .Lsh_not_lf
    beqz s3, .Lsh_newline
    li s3, 0
    j .Lsh_read
.Lsh_not_lf:
    li s3, 0
    li t1, 13
    bne t0, t1, .Lsh_not_cr
    li s3, 1
    j .Lsh_newline
.Lsh_not_cr:
    li t1, 8
    beq t0, t1, .Lsh_backspace
    li t1, 127
    beq t0, t1, .Lsh_backspace
    li t1, 32
    bltu t0, t1, .Lsh_read
    li t1, 127
    bgeu t0, t1, .Lsh_read
    li t1, 63
    bgeu s1, t1, .Lsh_overflow
    add t1, s0, s1
    sb t0, 0(t1)
    addi s1, s1, 1
    mv a0, t0
    jal ra, .Lsh_putc
    j .Lsh_read
.Lsh_overflow:
    li s6, 1
    j .Lsh_read
.Lsh_backspace:
    beqz s1, .Lsh_read
    addi s1, s1, -1
    la a0, .Lsh_erase
    jal ra, .Lsh_puts
    j .Lsh_read
.Lsh_newline:
    add t0, s0, s1
    sb zero, 0(t0)
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    bnez s6, .Lsh_too_long
    beqz s1, .Lsh_done
    mv a0, s0
    la a1, .Lsh_help_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_help
    mv a0, s0
    la a1, .Lsh_ps_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_ps
    mv a0, s0
    la a1, .Lsh_ticks_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_ticks
    mv a0, s0
    la a1, .Lsh_fault_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_fault
    mv a0, s0
    la a1, .Lsh_led_on_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_led_on
    mv a0, s0
    la a1, .Lsh_led_off_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_led_off
    mv a0, s0
    la a1, .Lsh_led_toggle_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_led_toggle
    mv a0, s0
    la a1, .Lsh_led_status_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_led_status
    mv a0, s0
    la a1, .Lsh_sleep_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_bad_sleep
    mv t0, s0
    la t1, .Lsh_sleep_prefix
.Lsh_prefix:
    lbu t2, 0(t1)
    beqz t2, .Lsh_sleep_parse
    lbu t3, 0(t0)
    bne t2, t3, .Lsh_unknown
    addi t0, t0, 1
    addi t1, t1, 1
    j .Lsh_prefix
.Lsh_help:
    la a0, .Lsh_help_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_too_long:
    la a0, .Lsh_long_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_unknown:
    la a0, .Lsh_unknown_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_ticks:
    la a0, .Lsh_ticks_text
    jal ra, .Lsh_puts
    jal ra, .Lsh_get_ticks
    jal ra, .Lsh_hex64
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_sleep_parse:
    lbu t1, 0(t0)
    beqz t1, .Lsh_bad_sleep
    li s5, 0
    li t4, 10
.Lsh_sleep_digit:
    lbu t1, 0(t0)
    beqz t1, .Lsh_sleep_start
    addi t1, t1, -48
    li t2, 9
    bgtu t1, t2, .Lsh_bad_sleep
    mulhu t2, s5, t4
    bnez t2, .Lsh_bad_sleep
    mul t2, s5, t4
    add s5, t2, t1
    bltu s5, t2, .Lsh_bad_sleep
    addi t0, t0, 1
    j .Lsh_sleep_digit
.Lsh_sleep_start:
    la a0, .Lsh_before_text
    jal ra, .Lsh_puts
    jal ra, .Lsh_get_ticks
    jal ra, .Lsh_hex64
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    mv a0, s5
    li a7, {sleep}
    ecall
    bnez a0, .Lsh_bad_sleep
    la a0, .Lsh_after_text
    jal ra, .Lsh_puts
    jal ra, .Lsh_get_ticks
    jal ra, .Lsh_hex64
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_bad_sleep:
    la a0, .Lsh_bad_sleep_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_ps:
    la a0, .Lsh_ps_header
    jal ra, .Lsh_puts
    li s4, 0
.Lsh_ps_next:
    li t0, {max_tasks}
    bgeu s4, t0, .Lsh_done
    mv a0, s4
    mv a1, s2
    li a2, 5
    li a7, {task_info}
    ecall
    li t0, -5
    beq a0, t0, .Lsh_ps_skip
    bnez a0, .Lsh_fail
    addi a0, s4, 48
    jal ra, .Lsh_putc
    li a0, 32
    jal ra, .Lsh_putc
    lbu t0, 8(s2)
    beqz t0, .Lsh_state_ready
    li t1, 1
    beq t0, t1, .Lsh_state_running
    li t1, 2
    beq t0, t1, .Lsh_state_blocked
    li t1, 3
    bne t0, t1, .Lsh_fail
    la a0, .Lsh_terminated
    j .Lsh_state_print
.Lsh_state_ready:
    la a0, .Lsh_ready
    j .Lsh_state_print
.Lsh_state_running:
    la a0, .Lsh_running
    j .Lsh_state_print
.Lsh_state_blocked:
    la a0, .Lsh_blocked
.Lsh_state_print:
    jal ra, .Lsh_puts
    li a0, 32
    jal ra, .Lsh_putc
    lw a0, 16(s2)
    li a1, 0
    jal ra, .Lsh_hex64
    li a0, 32
    jal ra, .Lsh_putc
    lw a0, 24(s2)
    lw a1, 28(s2)
    jal ra, .Lsh_hex64
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
.Lsh_ps_skip:
    addi s4, s4, 1
    j .Lsh_ps_next
.Lsh_fault:
    li a0, 2
    li a1, 1
    li a7, {send}
    ecall
    li t0, -2
    beq a0, t0, .Lsh_fault_done
    bnez a0, .Lsh_fail
    li a0, 2
    li a7, {recv}
    ecall
    li t0, -2
    bne a0, t0, .Lsh_fail
.Lsh_fault_done:
    li a0, 2
    mv a1, s2
    li a2, 5
    li a7, {task_info}
    ecall
    bnez a0, .Lsh_fail
    lbu t0, 8(s2)
    li t1, 3
    bne t0, t1, .Lsh_fail
    la a0, .Lsh_fault_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_led_on:
    li s4, {gpio_set_high}
    j .Lsh_led_request
.Lsh_led_off:
    li s4, {gpio_set_low}
    j .Lsh_led_request
.Lsh_led_toggle:
    li s4, {gpio_toggle}
    j .Lsh_led_request
.Lsh_led_status:
    li s4, {gpio_get_state}
.Lsh_led_request:
    li a0, 6
    mv a1, s4
    li a7, {send}
    ecall
    bnez a0, .Lsh_fail
    li a0, 6
    li a7, {recv}
    ecall
    li t0, 6
    bne a0, t0, .Lsh_fail
    bnez a1, .Lsh_fail
    beqz a2, .Lsh_led_print_off
    la a0, .Lsh_led_on_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_led_print_off:
    la a0, .Lsh_led_off_text
    jal ra, .Lsh_puts
.Lsh_done:
    li s1, 0
    li s6, 0
    j .Lsh_prompt
.Lsh_fail:
    li a0, 1
    li a7, {exit}
    ecall
    unimp

.Lsh_equal:
    lbu t0, 0(a0)
    lbu t1, 0(a1)
    bne t0, t1, .Lsh_not_equal
    beqz t0, .Lsh_equal_yes
    addi a0, a0, 1
    addi a1, a1, 1
    j .Lsh_equal
.Lsh_equal_yes:
    li a0, 1
    ret
.Lsh_not_equal:
    li a0, 0
    ret
.Lsh_get_ticks:
    li a7, {get_ticks}
    ecall
    .if {word_bytes} == 8
    srli a1, a0, 32
    .endif
    ret
.Lsh_hex64:
    addi sp, sp, -32
    REG_STORE ra, 0, sp
    REG_STORE s8, 1, sp
    mv s8, a0
    mv a0, a1
    jal ra, .Lsh_hex32
    mv a0, s8
    jal ra, .Lsh_hex32
    REG_LOAD s8, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 32
    ret
.Lsh_hex32:
    addi sp, sp, -32
    REG_STORE ra, 0, sp
    REG_STORE s9, 1, sp
    REG_STORE s10, 2, sp
    mv s9, a0
    li s10, 28
.Lsh_hex_digit:
    srl a0, s9, s10
    andi a0, a0, 15
    li t0, 10
    bltu a0, t0, .Lsh_hex_number
    addi a0, a0, 39
.Lsh_hex_number:
    addi a0, a0, 48
    jal ra, .Lsh_putc
    addi s10, s10, -4
    bgez s10, .Lsh_hex_digit
    REG_LOAD s10, 2, sp
    REG_LOAD s9, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 32
    ret
.Lsh_puts:
    addi sp, sp, -32
    REG_STORE ra, 0, sp
    REG_STORE s11, 1, sp
    mv s11, a0
.Lsh_puts_next:
    lbu a0, 0(s11)
    beqz a0, .Lsh_puts_done
    jal ra, .Lsh_putc
    addi s11, s11, 1
    j .Lsh_puts_next
.Lsh_puts_done:
    REG_LOAD s11, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 32
    ret
.Lsh_putc:
    mv a2, a0
    li a0, 0
    li a1, {write}
    li a3, 1
    li a4, 0
    li a7, {send}
    ecall
    bnez a0, .Lsh_fail
    li a0, 0
    li a7, {recv}
    ecall
    bnez a0, .Lsh_fail
    bnez a1, .Lsh_fail
    li t0, 1
    bne a2, t0, .Lsh_fail
    ret

    .balign 4
    .global fault_task
fault_task:
    li a0, 1
    li a7, {recv}
    ecall
    li t0, 1
    bne a0, t0, .Lsh_fail
    li t0, 0x80000000
    sb zero, 0(t0)
    j .Lsh_fail

.Lsh_prompt_text: .asciz "kestrel> "
.Lsh_newline_text: .asciz "\r\n"
.Lsh_erase: .asciz "\b \b"
.Lsh_help_cmd: .asciz "help"
.Lsh_ps_cmd: .asciz "ps"
.Lsh_ticks_cmd: .asciz "ticks"
.Lsh_fault_cmd: .asciz "fault"
.Lsh_led_on_cmd: .asciz "led on"
.Lsh_led_off_cmd: .asciz "led off"
.Lsh_led_toggle_cmd: .asciz "led toggle"
.Lsh_led_status_cmd: .asciz "led status"
.Lsh_sleep_cmd: .asciz "sleep"
.Lsh_sleep_prefix: .asciz "sleep "
.Lsh_help_text: .asciz "help ps ticks sleep <ms> fault led on|off|toggle|status\r\n"
.Lsh_led_on_text: .asciz "LED on\r\n"
.Lsh_led_off_text: .asciz "LED off\r\n"
.Lsh_long_text: .asciz "line too long\r\n"
.Lsh_unknown_text: .asciz "unknown command\r\n"
.Lsh_bad_sleep_text: .asciz "invalid sleep duration\r\n"
.Lsh_overrun: .asciz "\r\nUART RX overrun\r\n"
.Lsh_ticks_text: .asciz "ticks 0x"
.Lsh_before_text: .asciz "before 0x"
.Lsh_after_text: .asciz "after  0x"
.Lsh_ps_header: .asciz "ID STATE PRIORITY(hex) TICKS(hex)\r\n"
.Lsh_ready: .asciz "Ready"
.Lsh_running: .asciz "Running"
.Lsh_blocked: .asciz "Blocked"
.Lsh_terminated: .asciz "Terminated"
.Lsh_fault_text: .asciz "fault task Terminated\r\n"
    .option pop
"#,
    send = const crate::user::SYS_SEND,
    recv = const crate::user::SYS_RECV,
    exit = const crate::user::SYS_EXIT,
    sleep = const crate::user::SYS_SLEEP_MS,
    get_ticks = const crate::user::SYS_GET_TICKS,
    task_info = const crate::user::SYS_TASK_INFO,
    read = const crate::user_uart::CMD_UART_READ,
    write = const crate::user_uart::CMD_UART_WRITE,
    max_tasks = const crate::task::MAX_TASKS,
    word_bytes = const core::mem::size_of::<usize>(),
    gpio_set_high = const crate::user_gpio::CMD_GPIO_SET_HIGH,
    gpio_set_low = const crate::user_gpio::CMD_GPIO_SET_LOW,
    gpio_toggle = const crate::user_gpio::CMD_GPIO_TOGGLE,
    gpio_get_state = const crate::user_gpio::CMD_GPIO_GET_STATE,
);

extern "C" {
    pub fn shell_task();
    pub fn fault_task();
}
