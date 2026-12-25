struct CommandHelpEntry {
    name: &'static str,
    usage: &'static str,
    summary: &'static str,
    examples: &'static str,
}

macro_rules! command_help_table {
    ($(($name:literal, $usage:literal, $summary:literal, $examples:literal)),+ $(,)?) => {
        const COMMAND_HELP: &[CommandHelpEntry] = &[
            $(CommandHelpEntry {
                name: $name,
                usage: $usage,
                summary: $summary,
                examples: $examples,
            }),+
        ];

        core::arch::global_asm!(concat!(
            ".section .user.text,\"ax\"\n",
            ".balign 4\n",
            ".global shell_help_entries\n",
            "shell_help_entries:\n",
            $(
                ".asciz \"", $name, "\"\n",
                ".asciz \"", $usage, "\"\n",
                ".asciz \"", $summary, "\"\n",
                ".asciz \"", $examples, "\"\n",
            )+
            ".byte 0\n",
        ));
    };
}

command_help_table!(
    (
        "help",
        "help [comando]",
        "Muestra la tabla general o ayuda detallada.",
        r#"help grant\r\n"#
    ),
    (
        "clear",
        "clear",
        "Limpia la pantalla del terminal.",
        r#"clear\r\n"#
    ),
    (
        "ps",
        "ps",
        "Consulta tareas, estado, hart y tiempo ejecutado.",
        r#"ps\r\n"#
    ),
    (
        "ticks",
        "ticks",
        "Lee el contador monotónico del temporizador.",
        r#"ticks\r\n"#
    ),
    (
        "sleep",
        "sleep <ms>",
        "Duerme esta tarea usando SYS_SLEEP_MS.",
        r#"sleep 250\r\n"#
    ),
    (
        "sysinfo",
        "sysinfo",
        "Consulta plataforma y configuración mediante SYS_SYSINFO.",
        r#"sysinfo\r\n"#
    ),
    (
        "uptime",
        "uptime",
        "Calcula tiempo y carga media a partir de SYSINFO.",
        r#"uptime\r\n"#
    ),
    (
        "mon",
        "mon [segundos]",
        "Muestrea carga por hart y tarea; q cancela.",
        r#"mon 3\r\n"#
    ),
    (
        "caps",
        "caps [task_id]",
        "Inspecciona CSpace mediante SYS_CAP_INFO y SYSINFO.",
        r#"caps 2\r\n"#
    ),
    (
        "pmp",
        "pmp [task_id]",
        "Inspecciona regiones mediante SYS_PMP_INFO y SYSINFO.",
        r#"pmp 2\r\n"#
    ),
    (
        "grant",
        "grant <slot> <target_task_id> <rights>",
        "Delega una capacidad con derechos atenuados mediante SYS_CAP_GRANT.",
        r#"grant 3 4 R\r\n"#
    ),
    (
        "fault",
        "fault [mem|cap|spin]",
        "Prueba aislamiento PMP, denegación de capacidad y preempción.",
        r#"fault mem\r\nfault cap\r\nfault spin\r\n"#
    ),
    (
        "led",
        "led on|off|toggle|status|blink <ms>|blink off",
        "Controla el LED por IPC con gpio_server.",
        r#"led blink 250\r\nled off\r\n"#
    ),
    (
        "i2c",
        "i2c scan",
        "Sondea i2c_server mediante IPC; no accede a MMIO.",
        r#"i2c scan\r\n"#
    ),
    (
        "bench",
        "bench ipc [N]",
        "Measures synchronous IPC round trips.",
        r#"bench ipc 1000\r\n"#
    ),
    (
        "stress",
        "stress smp [N]",
        "Exercises IPC, CPU work and scheduling.",
        r#"stress smp 2000\r\n"#
    ),
    (
        "ls",
        "ls",
        "Lists files in the volatile RAM filesystem.",
        r#"ls\r\n"#
    ),
    (
        "cat",
        "cat <name>",
        "Reads a file from the storage service.",
        r#"cat note\r\n"#
    ),
    (
        "write",
        "write <name> <text>",
        "Creates or replaces a file in RAM.",
        r#"write note hello\r\n"#
    ),
    (
        "rm",
        "rm <name>",
        "Removes a file from RAM.",
        r#"rm note\r\n"#
    ),
    (
        "dmesg",
        "dmesg",
        "Displays the storage service event ring.",
        r#"dmesg\r\n"#
    ),
    (
        "bootsel",
        "bootsel",
        "Solicita SYS_BOOTSEL; QEMU responde ERR_UNSUPPORTED.",
        r#"bootsel\r\n"#
    ),
);

const _: () = {
    assert!(COMMAND_HELP.len() == 22);
    let mut index = 0;
    while index < COMMAND_HELP.len() {
        assert!(!COMMAND_HELP[index].name.is_empty());
        assert!(!COMMAND_HELP[index].usage.is_empty());
        assert!(!COMMAND_HELP[index].summary.is_empty());
        assert!(!COMMAND_HELP[index].examples.is_empty());
        index += 1;
    }
};

xlen_global_asm!(
    r#"
    .section .user.text,"ax"
    .option push
    .option norelax
    .balign 4
    .global shell_task
shell_task:
    addi sp, sp, -512
    la s0, _user_shell_bss
    addi s2, sp, 64
    li s1, 0
    li s3, 0
    li s6, 0
    sw zero, 576(s0)
    sw zero, 584(s0)
    sw zero, 592(s0)
    sw zero, 600(s0)
    la a0, .Lsh_banner_text
    jal ra, .Lsh_puts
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
    lw t1, 600(s0)
    beqz t1, .Lsh_normal_key
    sw zero, 600(s0)
    li t2, 1
    bne t1, t2, .Lsh_escape_arrow
    li t2, 91
    bne t0, t2, .Lsh_read
    li t1, 2
    sw t1, 600(s0)
    j .Lsh_read
.Lsh_escape_arrow:
    li t1, 65
    beq t0, t1, .Lsh_history_up
    li t1, 66
    beq t0, t1, .Lsh_history_down
    j .Lsh_read
.Lsh_normal_key:
    li t1, 27
    beq t0, t1, .Lsh_escape_start
    li t1, 3
    beq t0, t1, .Lsh_cancel_line
    li t1, 12
    beq t0, t1, .Lsh_clear_preserve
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
    li t1, 9
    beq t0, t1, .Lsh_complete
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
.Lsh_escape_start:
    li t1, 1
    sw t1, 600(s0)
    j .Lsh_read
.Lsh_cancel_line:
    li s1, 0
    li s6, 0
    sw zero, 592(s0)
    sb zero, 0(s0)
    la a0, .Lsh_cancel_text
    jal ra, .Lsh_puts
    j .Lsh_prompt
.Lsh_clear_preserve:
    la a0, .Lsh_clear_screen_text
    jal ra, .Lsh_puts
    la a0, .Lsh_prompt_text
    jal ra, .Lsh_puts
    li t1, 0
.Lsh_redraw_current:
    bgeu t1, s1, .Lsh_read
    add t2, s0, t1
    lbu a0, 0(t2)
    jal ra, .Lsh_putc
    addi t1, t1, 1
    j .Lsh_redraw_current
.Lsh_complete:
    jal ra, .Lsh_complete_command
    j .Lsh_read
.Lsh_history_save:
    lw t0, 584(s0)
    slli t1, t0, 6
    addi t1, t1, 64
    add t1, s0, t1
    li t2, 0
.Lsh_history_save_copy:
    bgeu t2, s1, .Lsh_history_save_end
    add t3, s0, t2
    lbu t4, 0(t3)
    sb t4, 0(t1)
    addi t1, t1, 1
    addi t2, t2, 1
    j .Lsh_history_save_copy
.Lsh_history_save_end:
    sb zero, 0(t1)
    addi t0, t0, 1
    andi t0, t0, 7
    sw t0, 584(s0)
    lw t0, 576(s0)
    li t1, 8
    bgeu t0, t1, .Lsh_history_save_return
    addi t0, t0, 1
    sw t0, 576(s0)
.Lsh_history_save_return:
    sw zero, 592(s0)
    ret
.Lsh_history_up:
    lw t1, 592(s0)
    lw t2, 576(s0)
    bgeu t1, t2, .Lsh_read
    bnez t1, .Lsh_history_up_advance
    addi t3, s0, 608
    li t4, 0
.Lsh_history_backup:
    bgeu t4, s1, .Lsh_history_backup_end
    add t5, s0, t4
    lbu t6, 0(t5)
    sb t6, 0(t3)
    addi t3, t3, 1
    addi t4, t4, 1
    j .Lsh_history_backup
.Lsh_history_backup_end:
    sb zero, 0(t3)
.Lsh_history_up_advance:
    addi t1, t1, 1
    sw t1, 592(s0)
    j .Lsh_history_load
.Lsh_history_down:
    lw t1, 592(s0)
    beqz t1, .Lsh_read
    addi t1, t1, -1
    sw t1, 592(s0)
    bnez t1, .Lsh_history_load
    addi t4, s0, 608
    mv t5, s0
    li t3, 0
.Lsh_history_restore:
    li t6, 63
    bgeu t3, t6, .Lsh_history_restore_end
    lbu t6, 0(t4)
    sb t6, 0(t5)
    beqz t6, .Lsh_history_restore_len
    addi t4, t4, 1
    addi t5, t5, 1
    addi t3, t3, 1
    j .Lsh_history_restore
.Lsh_history_restore_len:
    mv s1, t3
    jal ra, .Lsh_redraw
    j .Lsh_read
.Lsh_history_restore_end:
    sb zero, 0(t5)
    mv s1, t3
    jal ra, .Lsh_redraw
    j .Lsh_read
.Lsh_history_load:
    lw t2, 584(s0)
    sub t2, t2, t1
    andi t2, t2, 7
    slli t2, t2, 6
    addi t2, t2, 64
    add t4, s0, t2
    mv t5, s0
    li t3, 0
.Lsh_history_load_copy:
    li t6, 63
    bgeu t3, t6, .Lsh_history_load_end
    lbu t6, 0(t4)
    sb t6, 0(t5)
    beqz t6, .Lsh_history_load_len
    addi t4, t4, 1
    addi t5, t5, 1
    addi t3, t3, 1
    j .Lsh_history_load_copy
.Lsh_history_load_len:
    mv s1, t3
    jal ra, .Lsh_redraw
    j .Lsh_read
.Lsh_history_load_end:
    sb zero, 0(t5)
    mv s1, t3
    jal ra, .Lsh_redraw
    j .Lsh_read
.Lsh_redraw:
    addi sp, sp, -16
    REG_STORE ra, 0, sp
    REG_STORE s7, 1, sp
    la a0, .Lsh_redraw_prefix
    jal ra, .Lsh_puts
    la a0, .Lsh_prompt_text
    jal ra, .Lsh_puts
    li s7, 0
.Lsh_redraw_loop:
    bgeu s7, s1, .Lsh_redraw_done
    add t0, s0, s7
    lbu a0, 0(t0)
    jal ra, .Lsh_putc
    addi s7, s7, 1
    j .Lsh_redraw_loop
.Lsh_redraw_done:
    REG_LOAD s7, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 16
    ret
.Lsh_complete_command:
    addi sp, sp, -48
    REG_STORE ra, 0, sp
    REG_STORE s7, 1, sp
    REG_STORE s8, 2, sp
    REG_STORE s9, 3, sp
    REG_STORE s10, 4, sp
    REG_STORE s11, 5, sp
    la s7, .Lsh_completion_list
    mv s10, s0
    mv s11, s1
    li t0, 5
    bltu s1, t0, .Lsh_complete_init
    la t1, .Lsh_help_prefix
    mv t2, s0
.Lsh_complete_help_prefix:
    lbu t3, 0(t1)
    beqz t3, .Lsh_complete_help_mode
    lbu t4, 0(t2)
    bne t3, t4, .Lsh_complete_init
    addi t1, t1, 1
    addi t2, t2, 1
    j .Lsh_complete_help_prefix
.Lsh_complete_help_mode:
    la s7, .Lsh_help_completion_list
    addi s10, s0, 5
    addi s11, s1, -5
.Lsh_complete_init:
    li s8, 0
    li s9, 0
.Lsh_complete_scan:
    lbu t0, 0(s7)
    beqz t0, .Lsh_complete_result
    mv t1, s10
    mv t2, s7
    mv t3, s11
.Lsh_complete_prefix:
    beqz t3, .Lsh_complete_match
    lbu t4, 0(t1)
    lbu t5, 0(t2)
    beqz t5, .Lsh_complete_next
    bne t4, t5, .Lsh_complete_next
    addi t1, t1, 1
    addi t2, t2, 1
    addi t3, t3, -1
    j .Lsh_complete_prefix
.Lsh_complete_match:
    addi s8, s8, 1
    li t0, 1
    bne s8, t0, .Lsh_complete_next
    mv s9, s7
.Lsh_complete_next:
    lbu t0, 0(s7)
    beqz t0, .Lsh_complete_scan_done
    addi s7, s7, 1
    j .Lsh_complete_next
.Lsh_complete_scan_done:
    addi s7, s7, 1
    j .Lsh_complete_scan
.Lsh_complete_result:
    beqz s8, .Lsh_complete_restore
    li t0, 1
    bne s8, t0, .Lsh_complete_multiple
    add s7, s9, s11
    add s8, s0, s1
.Lsh_complete_append:
    li t0, 63
    bgeu s1, t0, .Lsh_complete_restore
    lbu s9, 0(s7)
    beqz s9, .Lsh_complete_restore
    sb s9, 0(s8)
    mv a0, s9
    jal ra, .Lsh_putc
    addi s7, s7, 1
    addi s8, s8, 1
    addi s1, s1, 1
    j .Lsh_complete_append
.Lsh_complete_multiple:
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    beq s10, s0, .Lsh_complete_regular_list
    la a0, .Lsh_help_completion_text
    jal ra, .Lsh_puts
    j .Lsh_complete_redraw
.Lsh_complete_regular_list:
    la a0, .Lsh_completion_text
    jal ra, .Lsh_puts
.Lsh_complete_redraw:
    jal ra, .Lsh_redraw
.Lsh_complete_restore:
    REG_LOAD s11, 5, sp
    REG_LOAD s10, 4, sp
    REG_LOAD s9, 3, sp
    REG_LOAD s8, 2, sp
    REG_LOAD s7, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 48
    ret
.Lsh_newline:
    add t0, s0, s1
    sb zero, 0(t0)
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    bnez s6, .Lsh_too_long
    beqz s1, .Lsh_done
    jal ra, .Lsh_history_save
    mv a0, s0
    la a1, .Lsh_help_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_help
    mv t0, s0
    la t1, .Lsh_help_prefix
.Lsh_help_match_prefix:
    lbu t2, 0(t1)
    beqz t2, .Lsh_help_match
    lbu t3, 0(t0)
    bne t2, t3, .Lsh_help_no_match
    addi t0, t0, 1
    addi t1, t1, 1
    j .Lsh_help_match_prefix
.Lsh_help_match:
    addi s7, s0, 5
    j .Lsh_help_detailed
.Lsh_help_no_match:
    mv a0, s0
    la a1, .Lsh_ls_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_storage_list
    mv a0, s0
    la a1, .Lsh_dmesg_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_storage_dmesg
    mv a0, s0
    la a1, .Lsh_cat_prefix
    jal ra, .Lsh_starts_with
    bnez a0, .Lsh_storage_cat
    mv a0, s0
    la a1, .Lsh_write_prefix
    jal ra, .Lsh_starts_with
    bnez a0, .Lsh_storage_write
    mv a0, s0
    la a1, .Lsh_rm_prefix
    jal ra, .Lsh_starts_with
    bnez a0, .Lsh_storage_remove
    mv a0, s0
    la a1, .Lsh_cat_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_storage_usage
    mv a0, s0
    la a1, .Lsh_write_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_storage_usage
    mv a0, s0
    la a1, .Lsh_rm_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_storage_usage
    mv a0, s0
    la a1, .Lsh_bench_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_bench_default
    mv a0, s0
    la a1, .Lsh_bench_prefix
    jal ra, .Lsh_starts_with
    bnez a0, .Lsh_bench_parse
    mv a0, s0
    la a1, .Lsh_stress_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_stress_default
    mv a0, s0
    la a1, .Lsh_stress_prefix
    jal ra, .Lsh_starts_with
    bnez a0, .Lsh_stress_parse
    mv a0, s0
    la a1, .Lsh_clear_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_clear
    mv a0, s0
    la a1, .Lsh_ps_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_ps
    mv a0, s0
    la a1, .Lsh_ticks_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_ticks
    mv a0, s0
    la a1, .Lsh_uptime_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_uptime
    mv a0, s0
    la a1, .Lsh_mon_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_mon_default
    mv a0, s0
    la a1, .Lsh_mon_prefix
    jal ra, .Lsh_starts_with
    bnez a0, .Lsh_mon_parse
    mv a0, s0
    la a1, .Lsh_fault_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_fault
    mv a0, s0
    la a1, .Lsh_fault_mem_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_fault
    mv a0, s0
    la a1, .Lsh_fault_cap_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_fault_cap
    mv a0, s0
    la a1, .Lsh_fault_spin_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_fault_spin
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
    la a1, .Lsh_led_blink_off_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_led_blink_off
    mv a0, s0
    la a1, .Lsh_sysinfo_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_sysinfo
    mv a0, s0
    la a1, .Lsh_caps_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_caps
    mv a0, s0
    la a1, .Lsh_caps_prefix
    jal ra, .Lsh_starts_with
    bnez a0, .Lsh_caps_parse
    mv a0, s0
    la a1, .Lsh_pmp_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_pmp
    mv a0, s0
    la a1, .Lsh_pmp_prefix
    jal ra, .Lsh_starts_with
    bnez a0, .Lsh_pmp_parse
    mv a0, s0
    la a1, .Lsh_i2c_scan_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_i2c_scan
    mv a0, s0
    la a1, .Lsh_bootsel_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_bootsel
    mv a0, s0
    la a1, .Lsh_grant_cmd
    jal ra, .Lsh_equal
    bnez a0, .Lsh_grant_usage
    mv a0, s0
    la a1, .Lsh_grant_prefix
    jal ra, .Lsh_starts_with
    bnez a0, .Lsh_grant_parse
    mv a0, s0
    la a1, .Lsh_led_blink_prefix
    jal ra, .Lsh_starts_with
    bnez a0, .Lsh_led_blink_parse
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
    la a0, .Lsh_help_header
    jal ra, .Lsh_puts
    la a0, .Lsh_help_system
    jal ra, .Lsh_puts
    la a0, .Lsh_help_security
    jal ra, .Lsh_puts
    la a0, .Lsh_help_fault
    jal ra, .Lsh_puts
    la a0, .Lsh_help_hardware
    jal ra, .Lsh_puts
    la a0, .Lsh_help_footer
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_help_detailed:
    addi sp, sp, -32
    REG_STORE ra, 0, sp
    REG_STORE s7, 1, sp
    REG_STORE s8, 2, sp
    la s8, shell_help_entries
.Lsh_help_lookup:
    lbu t0, 0(s8)
    beqz t0, .Lsh_help_unknown_command
    mv a0, s7
    mv a1, s8
    jal ra, .Lsh_equal
    bnez a0, .Lsh_help_found
    li t0, 4
.Lsh_help_skip_entry:
    lbu t1, 0(s8)
    addi s8, s8, 1
    bnez t1, .Lsh_help_skip_entry
    addi t0, t0, -1
    bnez t0, .Lsh_help_skip_entry
    j .Lsh_help_lookup
.Lsh_help_found:
.Lsh_help_skip_name:
    lbu t0, 0(s8)
    addi s8, s8, 1
    bnez t0, .Lsh_help_skip_name
    la a0, .Lsh_help_usage_label
    jal ra, .Lsh_puts
    mv a0, s8
    jal ra, .Lsh_puts
    la a0, .Lsh_help_line_end
    jal ra, .Lsh_puts
    la a0, .Lsh_help_description_label
    jal ra, .Lsh_puts
.Lsh_help_skip_usage:
    lbu t0, 0(s8)
    addi s8, s8, 1
    bnez t0, .Lsh_help_skip_usage
    mv a0, s8
    jal ra, .Lsh_puts
    la a0, .Lsh_help_line_end
    jal ra, .Lsh_puts
    la a0, .Lsh_help_examples_label
    jal ra, .Lsh_puts
.Lsh_help_skip_summary:
    lbu t0, 0(s8)
    addi s8, s8, 1
    bnez t0, .Lsh_help_skip_summary
    mv a0, s8
    jal ra, .Lsh_puts
    j .Lsh_help_restore
.Lsh_help_unknown_command:
    la a0, .Lsh_help_unknown_text
    jal ra, .Lsh_puts
.Lsh_help_restore:
    REG_LOAD s8, 2, sp
    REG_LOAD s7, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 32
    j .Lsh_done
.Lsh_too_long:
    la a0, .Lsh_long_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_unknown:
    la a0, .Lsh_unknown_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_bench_default:
    li s4, 1000
    li s9, 0
    j .Lsh_exchange_start
.Lsh_stress_default:
    li s4, 2000
    li s9, 1
    j .Lsh_exchange_start
.Lsh_bench_parse:
    li s9, 0
    addi a0, s0, 10
    j .Lsh_exchange_parse
.Lsh_stress_parse:
    li s9, 1
    addi a0, s0, 11
.Lsh_exchange_parse:
    jal ra, .Lsh_parse_decimal
    beqz a0, .Lsh_exchange_usage
    lbu t0, 0(a2)
    bnez t0, .Lsh_exchange_usage
    beqz a1, .Lsh_exchange_usage
    li t0, 5000
    bgtu a1, t0, .Lsh_exchange_usage
    mv s4, a1
    j .Lsh_exchange_start
.Lsh_exchange_usage:
    la a0, .Lsh_exchange_usage_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_exchange_start:
    li a2, {log_bench}
    beqz s9, .Lsh_exchange_log
    li a2, {log_stress}
.Lsh_exchange_log:
    jal ra, .Lsh_log_event
    mv a0, s2
    li a7, {sysinfo}
    ecall
    bnez a0, .Lsh_exchange_setup_failure
    lw t0, 24(s2)
    sw t0, 176(s2)
    lw t1, 28(s2)
    sw t1, 180(s2)
    or t0, t0, t1
    beqz t0, .Lsh_exchange_setup_failure
    li s5, 0
    li s6, 0
    li s10, 0
    li s11, 0
    sw zero, 196(s2)
    li s7, {worker_bench}
    beqz s9, .Lsh_exchange_timing_start
    li s7, {worker_stress}
.Lsh_exchange_timing_start:
    jal ra, .Lsh_get_ticks
    sw a0, 160(s2)
    sw a1, 164(s2)
.Lsh_exchange_loop:
    bgeu s5, s4, .Lsh_exchange_finish
    li a0, 7
    mv a1, s7
    mv a2, s5
    li a3, 0
    li a4, 0
    li a5, 500
    li a7, {send_timeout}
    ecall
    bnez a0, .Lsh_exchange_ipc_error
    beqz s9, .Lsh_exchange_receive
    li t0, 512
.Lsh_exchange_work:
    addi t0, t0, -1
    bnez t0, .Lsh_exchange_work
    li a7, {yield_sys}
    ecall
    li a0, 4
    addi a1, s2, 320
    li a2, 5
    li a7, {task_info}
    ecall
    bnez a0, .Lsh_exchange_failure
    lw t0, 368(s2)
    li t1, 2
    bgeu t0, t1, .Lsh_exchange_receive
    beq a1, t0, .Lsh_exchange_receive
    li s10, 3
.Lsh_exchange_receive:
    li a0, 7
    li a1, 500
    li a7, {recv_timeout}
    ecall
    li t0, 7
    bne a0, t0, .Lsh_exchange_ipc_error
    sw a3, 196(s2)
    bne a1, s7, .Lsh_exchange_integrity_error
    bne a2, s5, .Lsh_exchange_integrity_error
    addi t0, s5, 1
    bne a3, t0, .Lsh_exchange_integrity_error
    bnez a4, .Lsh_exchange_integrity_error
    addi s5, s5, 1
    j .Lsh_exchange_loop
.Lsh_exchange_integrity_error:
    addi s6, s6, 1
    j .Lsh_exchange_finish
.Lsh_exchange_ipc_error:
    li t0, {timed_out}
    bne a0, t0, .Lsh_exchange_failure
    addi s11, s11, 1
    j .Lsh_exchange_finish
.Lsh_exchange_failure:
    addi s6, s6, 1
    j .Lsh_exchange_finish
.Lsh_exchange_setup_failure:
    la a0, .Lsh_exchange_bad_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_exchange_finish:
    jal ra, .Lsh_get_ticks
    sw a0, 168(s2)
    sw a1, 172(s2)
    sw s5, 184(s2)
    addi a0, s2, 160
    jal ra, bench_times
    la a0, .Lsh_exchange_count_text
    jal ra, .Lsh_puts
    mv a0, s5
    jal ra, .Lsh_print_u32
    la a0, .Lsh_exchange_worker_text
    jal ra, .Lsh_puts
    lw a0, 196(s2)
    jal ra, .Lsh_print_u32
    la a0, .Lsh_exchange_elapsed_text
    jal ra, .Lsh_puts
    lw a0, 188(s2)
    jal ra, .Lsh_print_u32
    la a0, .Lsh_exchange_mean_text
    jal ra, .Lsh_puts
    lw a0, 192(s2)
    jal ra, .Lsh_print_u32
    la a0, .Lsh_exchange_errors_text
    jal ra, .Lsh_puts
    mv a0, s6
    jal ra, .Lsh_print_u32
    la a0, .Lsh_exchange_timeouts_text
    jal ra, .Lsh_puts
    mv a0, s11
    jal ra, .Lsh_print_u32
    beqz s9, .Lsh_exchange_status
    la a0, .Lsh_exchange_harts_text
    jal ra, .Lsh_puts
    mv a0, s10
    jal ra, .Lsh_print_u32
.Lsh_exchange_status:
    bnez s6, .Lsh_exchange_bad_status
    bnez s11, .Lsh_exchange_bad_status
    bne s5, s4, .Lsh_exchange_bad_status
    beqz s9, .Lsh_exchange_ok
    li t0, 3
    bne s10, t0, .Lsh_exchange_inconclusive
.Lsh_exchange_ok:
    la a0, .Lsh_exchange_ok_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_exchange_bad_status:
    la a0, .Lsh_exchange_bad_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_exchange_inconclusive:
    la a0, .Lsh_exchange_inconclusive_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_clear:
    la a0, .Lsh_clear_screen_text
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
.Lsh_uptime:
    mv a0, s2
    li a7, {sysinfo}
    ecall
    bnez a0, .Lsh_fail
.if {word_bytes} == 8
    ld a0, 80(s2)
    ld a1, 24(s2)
.else
    lw a0, 80(s2)
    lw a1, 84(s2)
    lw a2, 24(s2)
    lw a3, 28(s2)
.endif
    jal ra, uptime_components
.if {word_bytes} == 8
    sw a0, 160(s2)
    srli t0, a0, 32
    sw t0, 164(s2)
.else
    sw a0, 160(s2)
    sw a1, 164(s2)
.endif
    la a0, .Lsh_uptime_label
    jal ra, .Lsh_puts
.if {word_bytes} == 8
    lwu a0, 164(s2)
.else
    lw a0, 164(s2)
.endif
    li t0, 10
    bgeu a0, t0, .Lsh_uptime_hours
    li a0, 48
    jal ra, .Lsh_putc
.if {word_bytes} == 8
    lwu a0, 164(s2)
.else
    lw a0, 164(s2)
.endif
    jal ra, .Lsh_print_u32
.Lsh_uptime_hours:
    li a0, 58
    jal ra, .Lsh_putc
    lw t0, 160(s2)
    srli a0, t0, 26
    andi a0, a0, 63
    jal ra, .Lsh_print_two_digits
    li a0, 58
    jal ra, .Lsh_putc
    lw t0, 160(s2)
    srli a0, t0, 20
    andi a0, a0, 63
    jal ra, .Lsh_print_two_digits
    li a0, 46
    jal ra, .Lsh_putc
    lw t0, 160(s2)
    andi a0, t0, 1023
    jal ra, .Lsh_print_three_digits
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    la a0, .Lsh_cpu_active_text
    jal ra, .Lsh_puts
.if {word_bytes} == 8
    ld a0, 88(s2)
    ld a1, 104(s2)
.else
    lw a0, 88(s2)
    lw a1, 92(s2)
    lw a2, 104(s2)
    lw a3, 108(s2)
.endif
    jal ra, active_percentage
    sw a0, 168(s2)
    la a0, .Lsh_hart0_label
    jal ra, .Lsh_puts
    lw a0, 168(s2)
    jal ra, .Lsh_print_u32
    li a0, 37
    jal ra, .Lsh_putc
.if {word_bytes} == 8
    ld a0, 96(s2)
    ld a1, 112(s2)
.else
    lw a0, 96(s2)
    lw a1, 100(s2)
    lw a2, 112(s2)
    lw a3, 116(s2)
.endif
    jal ra, active_percentage
    sw a0, 172(s2)
    la a0, .Lsh_hart1_label
    jal ra, .Lsh_puts
    lw a0, 172(s2)
    jal ra, .Lsh_print_u32
    li a0, 37
    jal ra, .Lsh_putc
    la a0, .Lsh_average_label
    jal ra, .Lsh_puts
    lw t0, 168(s2)
    lw t1, 172(s2)
    add t0, t0, t1
    srli a0, t0, 1
    jal ra, .Lsh_print_u32
    li a0, 37
    jal ra, .Lsh_putc
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_mon_default:
    li s5, 3
    j .Lsh_mon_start
.Lsh_mon_parse:
    addi t0, s0, 4
    lbu t1, 0(t0)
    beqz t1, .Lsh_mon_bad_usage
    li s5, 0
    li t4, 10
.Lsh_mon_digit:
    lbu t1, 0(t0)
    beqz t1, .Lsh_mon_range_check
    addi t1, t1, -48
    li t2, 9
    bgtu t1, t2, .Lsh_mon_bad_usage
    mulhu t2, s5, t4
    bnez t2, .Lsh_mon_bad_usage
    mul t2, s5, t4
    add s5, t2, t1
    bltu s5, t2, .Lsh_mon_bad_usage
    addi t0, t0, 1
    j .Lsh_mon_digit
.Lsh_mon_range_check:
    li t0, 1
    bltu s5, t0, .Lsh_mon_bad_usage
    li t0, 10
    bltu t0, s5, .Lsh_mon_bad_usage
.Lsh_mon_start:
    la a0, .Lsh_mon_start_text
    jal ra, .Lsh_puts
    mv a0, s2
    li a7, {sysinfo}
    ecall
    bnez a0, .Lsh_fail
    mv t0, s2
    addi t1, s2, 128
    li t2, 30
.Lsh_mon_save_system:
    lw t3, 0(t0)
    sw t3, 0(t1)
    addi t0, t0, 4
    addi t1, t1, 4
    addi t2, t2, -1
    bnez t2, .Lsh_mon_save_system
    li s4, 0
.Lsh_mon_save_tasks:
    li t0, {max_tasks}
    bgeu s4, t0, .Lsh_mon_wait_start
    mv a0, s4
    addi a1, s2, 320
    li a2, 5
    li a7, {task_info}
    ecall
    li t0, -5
    beq a0, t0, .Lsh_mon_task_empty
    bnez a0, .Lsh_fail
    j .Lsh_mon_task_save
.Lsh_mon_task_empty:
    addi t0, s4, 0
    slli t0, t0, 3
    add t0, s2, t0
    sw zero, 256(t0)
    sw zero, 260(t0)
    j .Lsh_mon_task_next
.Lsh_mon_task_save:
    addi t0, s4, 0
    slli t0, t0, 3
    add t0, s2, t0
    lw t1, 376(s2)
    lw t2, 380(s2)
    sw t1, 256(t0)
    sw t2, 260(t0)
.Lsh_mon_task_next:
    addi s4, s4, 1
    j .Lsh_mon_save_tasks
.Lsh_mon_wait_start:
    li s6, 10
.Lsh_mon_wait:
    li a0, 100
    li a7, {sleep}
    ecall
    bnez a0, .Lsh_fail
    li a0, 0
    li a1, {poll_read}
    li a2, 0
    li a3, 0
    li a4, 0
    li a7, {send}
    ecall
    bnez a0, .Lsh_fail
    li a0, 0
    li a7, {recv}
    ecall
    bnez a0, .Lsh_fail
    li t0, -2
    beq a1, t0, .Lsh_mon_poll_done
    bnez a1, .Lsh_fail
    li t0, 113
    beq a2, t0, .Lsh_mon_cancel
    li t0, 3
    beq a2, t0, .Lsh_mon_cancel
.Lsh_mon_poll_done:
    addi s6, s6, -1
    bnez s6, .Lsh_mon_wait
    mv a0, s2
    li a7, {sysinfo}
    ecall
    bnez a0, .Lsh_fail
.if {word_bytes} == 8
    lwu t0, 88(s2)
    lwu t1, 216(s2)
    subw t0, t0, t1
    lwu t1, 104(s2)
    lwu t2, 232(s2)
    subw t1, t1, t2
    lwu t2, 96(s2)
    lwu t3, 224(s2)
    subw t2, t2, t3
    lwu t3, 112(s2)
    lwu t4, 240(s2)
    subw t3, t3, t4
.else
    lw t0, 88(s2)
    lw t1, 216(s2)
    sub t0, t0, t1
    lw t1, 104(s2)
    lw t2, 232(s2)
    sub t1, t1, t2
    lw t2, 96(s2)
    lw t3, 224(s2)
    sub t2, t2, t3
    lw t3, 112(s2)
    lw t4, 240(s2)
    sub t3, t3, t4
.endif
    sw t0, 400(s2)
    sw t1, 404(s2)
    sw t2, 416(s2)
    sw t3, 420(s2)
    lw t0, 400(s2)
    lw t1, 404(s2)
    beqz t0, .Lsh_mon_zero_hart0
    sub t2, t0, t1
    li t3, 100
    mul t2, t2, t3
    divu t2, t2, t0
    j .Lsh_mon_store_hart0
.Lsh_mon_zero_hart0:
    li t2, 0
.Lsh_mon_store_hart0:
    sw t2, 408(s2)
    li t3, 100
    sub t3, t3, t2
    sw t3, 412(s2)
    lw t0, 416(s2)
    lw t1, 420(s2)
    beqz t0, .Lsh_mon_zero_hart1
    sub t2, t0, t1
    li t3, 100
    mul t2, t2, t3
    divu t2, t2, t0
    j .Lsh_mon_store_hart1
.Lsh_mon_zero_hart1:
    li t2, 0
.Lsh_mon_store_hart1:
    sw t2, 424(s2)
    li t3, 100
    sub t3, t3, t2
    sw t3, 428(s2)
    la a0, .Lsh_mon_header_text
    jal ra, .Lsh_puts
    la a0, .Lsh_mon_hart0_text
    jal ra, .Lsh_puts
    lw a0, 408(s2)
    jal ra, .Lsh_print_u32
    la a0, .Lsh_mon_idle_text
    jal ra, .Lsh_puts
    lw a0, 412(s2)
    jal ra, .Lsh_print_u32
    li a0, 37
    jal ra, .Lsh_putc
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    la a0, .Lsh_mon_hart1_text
    jal ra, .Lsh_puts
    lw a0, 424(s2)
    jal ra, .Lsh_print_u32
    la a0, .Lsh_mon_idle_text
    jal ra, .Lsh_puts
    lw a0, 428(s2)
    jal ra, .Lsh_print_u32
    li a0, 37
    jal ra, .Lsh_putc
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    li s4, 0
.Lsh_mon_print_tasks:
    li t0, {max_tasks}
    bgeu s4, t0, .Lsh_mon_update_baseline
    mv a0, s4
    addi a1, s2, 320
    li a2, 5
    li a7, {task_info}
    ecall
    li t0, -5
    beq a0, t0, .Lsh_mon_print_next
    bnez a0, .Lsh_fail
    addi t0, s4, 0
    slli t0, t0, 3
    add t0, s2, t0
.if {word_bytes} == 8
    lwu t1, 376(s2)
    lwu t2, 256(t0)
    subw t1, t1, t2
.else
    lw t1, 376(s2)
    lw t2, 256(t0)
    sub t1, t1, t2
.endif
    sw t1, 432(s2)
    lw t2, 328(s2)
    li t3, 1
    beq t2, t3, .Lsh_mon_print_task
    beqz t1, .Lsh_mon_print_next
.Lsh_mon_print_task:
    la a0, .Lsh_mon_task_text
    jal ra, .Lsh_puts
    mv a0, s4
    jal ra, .Lsh_print_u32
    la a0, .Lsh_mon_ticks_text
    jal ra, .Lsh_puts
    lw a0, 432(s2)
    jal ra, .Lsh_print_u32
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
.Lsh_mon_print_next:
    addi s4, s4, 1
    j .Lsh_mon_print_tasks
.Lsh_mon_update_baseline:
    mv t0, s2
    addi t1, s2, 128
    li t2, 30
.Lsh_mon_update_system:
    lw t3, 0(t0)
    sw t3, 0(t1)
    addi t0, t0, 4
    addi t1, t1, 4
    addi t2, t2, -1
    bnez t2, .Lsh_mon_update_system
    li s4, 0
.Lsh_mon_update_tasks:
    li t0, {max_tasks}
    bgeu s4, t0, .Lsh_mon_second_done
    mv a0, s4
    addi a1, s2, 320
    li a2, 5
    li a7, {task_info}
    ecall
    li t0, -5
    beq a0, t0, .Lsh_mon_update_empty
    bnez a0, .Lsh_fail
    addi t0, s4, 0
    slli t0, t0, 3
    add t0, s2, t0
    lw t1, 376(s2)
    lw t2, 380(s2)
    sw t1, 256(t0)
    sw t2, 260(t0)
    j .Lsh_mon_update_next
.Lsh_mon_update_empty:
    addi t0, s4, 0
    slli t0, t0, 3
    add t0, s2, t0
    sw zero, 256(t0)
    sw zero, 260(t0)
.Lsh_mon_update_next:
    addi s4, s4, 1
    j .Lsh_mon_update_tasks
.Lsh_mon_second_done:
    mv t0, s2
    addi t1, s2, 128
    li t2, 30
.Lsh_mon_copy_current:
    lw t3, 0(t0)
    sw t3, 0(t1)
    addi t0, t0, 4
    addi t1, t1, 4
    addi t2, t2, -1
    bnez t2, .Lsh_mon_copy_current
    addi s5, s5, -1
    bnez s5, .Lsh_mon_wait_start
    la a0, .Lsh_mon_complete_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_mon_cancel:
    la a0, .Lsh_mon_cancel_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_mon_bad_usage:
    la a0, .Lsh_mon_usage_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_i2c_scan:
    li a2, {log_i2c}
    jal ra, .Lsh_log_event
    li a0, 3
    li a1, {i2c_scan}
    li a2, 0
    li a3, 0
    li a4, 0
    li a7, {send}
    ecall
    bnez a0, .Lsh_i2c_error
    li a0, 3
    li a7, {recv}
    ecall
    li t0, 3
    bne a0, t0, .Lsh_i2c_error
    andi t0, a1, 1
    bnez t0, .Lsh_i2c_controller_error
.if {word_bytes} == 8
    sd a1, 384(s2)
    sd a2, 392(s2)
    sd a3, 400(s2)
    sd a4, 408(s2)
.else
    sw a1, 384(s2)
    sw a2, 388(s2)
    sw a3, 392(s2)
    sw a4, 396(s2)
.endif
    la a0, .Lsh_i2c_header_text
    jal ra, .Lsh_puts
    li s5, 0
    li s6, 0
.Lsh_i2c_address_loop:
    li t0, 128
    bgeu s6, t0, .Lsh_i2c_scan_done
.if {word_bytes} == 8
    srli t0, s6, 6
    andi t1, s6, 63
    slli t0, t0, 3
    add t0, t0, s2
    addi t0, t0, 384
    ld t2, 0(t0)
.else
    srli t0, s6, 5
    andi t1, s6, 31
    slli t0, t0, 2
    add t0, t0, s2
    addi t0, t0, 384
    lw t2, 0(t0)
.endif
    srl t2, t2, t1
    andi t2, t2, 1
    beqz t2, .Lsh_i2c_address_next
    la a0, .Lsh_i2c_address_prefix
    jal ra, .Lsh_puts
    mv a0, s6
    jal ra, .Lsh_hex_byte
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    addi s5, s5, 1
.Lsh_i2c_address_next:
    addi s6, s6, 1
    j .Lsh_i2c_address_loop
.Lsh_i2c_scan_done:
    bnez s5, .Lsh_done
    la a0, .Lsh_i2c_empty_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_i2c_error:
    la a0, .Lsh_i2c_error_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_i2c_controller_error:
    mv s6, a3
    li t0, {i2c_timeout}
    beq a2, t0, .Lsh_i2c_timeout
    la a0, .Lsh_i2c_abort_text
    j .Lsh_i2c_report_controller_error
.Lsh_i2c_timeout:
    la a0, .Lsh_i2c_timeout_text
.Lsh_i2c_report_controller_error:
    jal ra, .Lsh_puts
    mv a0, s6
    jal ra, .Lsh_hex_byte
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_sysinfo:
    mv a0, s2
    li a7, {sysinfo}
    ecall
    bnez a0, .Lsh_fail
    la a0, .Lsh_sysinfo_header
    jal ra, .Lsh_puts
    la a0, .Lsh_arch_label
    jal ra, .Lsh_puts
    lw t0, 0(s2)
    li t1, 32
    beq t0, t1, .Lsh_arch_rv32
    la a0, .Lsh_rv64_text
    j .Lsh_sysinfo_arch
.Lsh_arch_rv32:
    la a0, .Lsh_rv32_text
.Lsh_sysinfo_arch:
    jal ra, .Lsh_puts
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    la a0, .Lsh_platform_label
    jal ra, .Lsh_puts
    lw t0, 8(s2)
    li t1, 1
    beq t0, t1, .Lsh_platform_qemu
    la a0, .Lsh_rp2350_text
    j .Lsh_sysinfo_platform
.Lsh_platform_qemu:
    la a0, .Lsh_qemu_text
.Lsh_sysinfo_platform:
    jal ra, .Lsh_puts
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    la a0, .Lsh_pmp_mode_label
    jal ra, .Lsh_puts
    lw t0, 16(s2)
    li t1, 1
    beq t0, t1, .Lsh_mode_tor
    la a0, .Lsh_napot32_text
    j .Lsh_sysinfo_mode
.Lsh_mode_tor:
    la a0, .Lsh_tor_text
.Lsh_sysinfo_mode:
    jal ra, .Lsh_puts
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    la a0, .Lsh_timer_label
    li a1, 24
    jal ra, .Lsh_print_field
    la a0, .Lsh_max_tasks_label
    li a1, 32
    jal ra, .Lsh_print_field
    la a0, .Lsh_abi_version_label
    li a1, 40
    jal ra, .Lsh_print_field
    la a0, .Lsh_shell_version_label
    li a1, 48
    jal ra, .Lsh_print_field
    la a0, .Lsh_harts_label
    jal ra, .Lsh_puts
    lw t0, 56(s2)
    addi a0, t0, 48
    jal ra, .Lsh_putc
    li a0, 47
    jal ra, .Lsh_putc
    lw t0, 64(s2)
    addi a0, t0, 48
    jal ra, .Lsh_putc
    la a0, .Lsh_harts_active_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_caps:
    li s5, 1
    j .Lsh_caps_start
.Lsh_caps_parse:
    mv a0, s0
    addi a0, a0, 5
    jal ra, .Lsh_parse_decimal
    beqz a0, .Lsh_task_invalid
    li t0, {max_tasks}
    bgeu a1, t0, .Lsh_task_invalid
    lbu t0, 0(a2)
    bnez t0, .Lsh_task_invalid
    mv s5, a1
.Lsh_caps_start:
    la a0, .Lsh_caps_header
    jal ra, .Lsh_puts
    la a0, .Lsh_task_label
    jal ra, .Lsh_puts
    addi a0, s5, 48
    jal ra, .Lsh_putc
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    li s4, 0
.Lsh_caps_next:
    li t0, {max_caps}
    bgeu s4, t0, .Lsh_done
    mv a0, s5
    mv a1, s4
    mv a2, s2
    li a7, {cap_info}
    ecall
    li t0, -7
    beq a0, t0, .Lsh_caps_skip
    li t0, -5
    beq a0, t0, .Lsh_task_missing
    bnez a0, .Lsh_fail
    addi a0, s4, 48
    jal ra, .Lsh_putc
    la a0, .Lsh_column_space
    jal ra, .Lsh_puts
    lw t0, 8(s2)
    li t1, 1
    beq t0, t1, .Lsh_cap_endpoint
    li t1, 2
    beq t0, t1, .Lsh_cap_irq
    li t1, 3
    beq t0, t1, .Lsh_cap_sysinfo
    li t1, 4
    beq t0, t1, .Lsh_cap_fault
    j .Lsh_fail
.Lsh_cap_endpoint:
    la a0, .Lsh_cap_endpoint_text
    j .Lsh_cap_type
.Lsh_cap_irq:
    la a0, .Lsh_cap_irq_text
    j .Lsh_cap_type
.Lsh_cap_sysinfo:
    la a0, .Lsh_cap_sysinfo_text
    j .Lsh_cap_type
.Lsh_cap_fault:
    la a0, .Lsh_cap_fault_text
.Lsh_cap_type:
    jal ra, .Lsh_puts
    mv a0, s2
    addi a0, a0, 16
    jal ra, .Lsh_print_u64
    la a0, .Lsh_column_space
    jal ra, .Lsh_puts
    lw a0, 24(s2)
    jal ra, .Lsh_print_rights
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
.Lsh_caps_skip:
    addi s4, s4, 1
    j .Lsh_caps_next
.Lsh_pmp:
    li s5, 1
    j .Lsh_pmp_start
.Lsh_pmp_parse:
    mv a0, s0
    addi a0, a0, 4
    jal ra, .Lsh_parse_decimal
    beqz a0, .Lsh_task_invalid
    li t0, {max_tasks}
    bgeu a1, t0, .Lsh_task_invalid
    lbu t0, 0(a2)
    bnez t0, .Lsh_task_invalid
    mv s5, a1
.Lsh_pmp_start:
    mv a0, s5
    mv a1, s2
    li a2, 5
    li a7, {task_info}
    ecall
    li t0, -5
    beq a0, t0, .Lsh_task_missing
    bnez a0, .Lsh_fail
    la a0, .Lsh_pmp_header
    jal ra, .Lsh_puts
    la a0, .Lsh_task_label
    jal ra, .Lsh_puts
    addi a0, s5, 48
    jal ra, .Lsh_putc
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    li s4, 0
.Lsh_pmp_next:
    li t0, {max_pmp}
    bgeu s4, t0, .Lsh_done
    mv a0, s5
    mv a1, s4
    mv a2, s2
    li a7, {pmp_info}
    ecall
    li t0, -5
    beq a0, t0, .Lsh_pmp_skip
    bnez a0, .Lsh_fail
    addi a0, s4, 48
    jal ra, .Lsh_putc
    la a0, .Lsh_column_space
    jal ra, .Lsh_puts
    mv a0, s2
    addi a0, a0, 8
    jal ra, .Lsh_print_u64
    la a0, .Lsh_column_space
    jal ra, .Lsh_puts
    mv a0, s2
    addi a0, a0, 16
    jal ra, .Lsh_print_u64
    la a0, .Lsh_column_space
    jal ra, .Lsh_puts
    lw t0, 24(s2)
    li t1, 1
    beq t0, t1, .Lsh_mode_print_tor
    la a0, .Lsh_napot_text
    j .Lsh_mode_print
.Lsh_mode_print_tor:
    la a0, .Lsh_tor_text
.Lsh_mode_print:
    jal ra, .Lsh_puts
    la a0, .Lsh_column_space
    jal ra, .Lsh_puts
    lw t0, 32(s2)
    li t1, 5
    beq t0, t1, .Lsh_perm_rx
    li t1, 3
    beq t0, t1, .Lsh_perm_rw
    beqz t0, .Lsh_perm_none
    j .Lsh_fail
.Lsh_perm_rx:
    la a0, .Lsh_perm_rx_text
    j .Lsh_perm_print
.Lsh_perm_rw:
    la a0, .Lsh_perm_rw_text
    j .Lsh_perm_print
.Lsh_perm_none:
    la a0, .Lsh_perm_none_text
.Lsh_perm_print:
    jal ra, .Lsh_puts
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
.Lsh_pmp_skip:
    addi s4, s4, 1
    j .Lsh_pmp_next
.Lsh_task_missing:
    la a0, .Lsh_task_missing_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_task_invalid:
    la a0, .Lsh_task_invalid_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_bootsel:
    li a7, {bootsel}
    ecall
    li t0, -8
    beq a0, t0, .Lsh_bootsel_unsupported
    bnez a0, .Lsh_fail
    j .Lsh_done
.Lsh_bootsel_unsupported:
    la a0, .Lsh_bootsel_unsupported_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_grant_parse:
    mv a0, s0
    addi a0, a0, 6
    jal ra, .Lsh_parse_decimal
    beqz a0, .Lsh_grant_usage
    li t0, {max_caps}
    bgeu a1, t0, .Lsh_grant_usage
    mv s4, a1
    mv t0, a2
    lbu t1, 0(t0)
    li t2, 32
    bne t1, t2, .Lsh_grant_usage
    addi a0, t0, 1
    jal ra, .Lsh_parse_decimal
    beqz a0, .Lsh_grant_usage
    li t0, {max_tasks}
    bgeu a1, t0, .Lsh_grant_usage
    mv s5, a1
    mv t0, a2
    lbu t1, 0(t0)
    li t2, 32
    bne t1, t2, .Lsh_grant_usage
    addi s8, t0, 1
    li s6, 0
.Lsh_grant_rights_loop:
    mv a0, s8
    la a1, .Lsh_right_send
    jal ra, .Lsh_right_token
    bnez a0, .Lsh_grant_right_send
    mv a0, s8
    la a1, .Lsh_right_recv
    jal ra, .Lsh_right_token
    bnez a0, .Lsh_grant_right_recv
    mv a0, s8
    la a1, .Lsh_right_irq
    jal ra, .Lsh_right_token
    bnez a0, .Lsh_grant_right_irq
    mv a0, s8
    la a1, .Lsh_right_sysinfo
    jal ra, .Lsh_right_token
    bnez a0, .Lsh_grant_right_sysinfo
    mv a0, s8
    la a1, .Lsh_right_grant
    jal ra, .Lsh_right_token
    bnez a0, .Lsh_grant_right_grant
    mv a0, s8
    la a1, .Lsh_right_reboot
    jal ra, .Lsh_right_token
    bnez a0, .Lsh_grant_right_reboot
    j .Lsh_grant_bad_rights
.Lsh_grant_right_send:
    ori s6, s6, 1
    j .Lsh_grant_right_advance
.Lsh_grant_right_recv:
    ori s6, s6, 2
    j .Lsh_grant_right_advance
.Lsh_grant_right_irq:
    ori s6, s6, 4
    j .Lsh_grant_right_advance
.Lsh_grant_right_sysinfo:
    ori s6, s6, 8
    j .Lsh_grant_right_advance
.Lsh_grant_right_grant:
    ori s6, s6, 16
    j .Lsh_grant_right_advance
.Lsh_grant_right_reboot:
    ori s6, s6, 32
.Lsh_grant_right_advance:
    mv s8, a1
    lbu t0, 0(s8)
    bnez t0, .Lsh_grant_rights_loop
    li s7, 0
.Lsh_grant_target_scan:
    li t0, {max_caps}
    bgeu s7, t0, .Lsh_grant_target_error
    li a0, 1
    mv a1, s7
    mv a2, s2
    li a7, {cap_info}
    ecall
    li t0, {invalid_cap}
    beq a0, t0, .Lsh_grant_target_next
    bnez a0, .Lsh_fail
    lw t0, 8(s2)
    li t1, 1
    bne t0, t1, .Lsh_grant_target_next
    lw t0, 16(s2)
    bne t0, s5, .Lsh_grant_target_next
    lw t0, 24(s2)
    andi t0, t0, 1
    beqz t0, .Lsh_grant_target_next
    mv a0, s4
    mv a1, s7
    mv a2, s6
    li a7, {grant}
    ecall
    li t0, {max_caps}
    bltu a0, t0, .Lsh_grant_success
    li t0, {permission_denied}
    beq a0, t0, .Lsh_grant_denied
    li t0, {cap_space_full}
    beq a0, t0, .Lsh_grant_full
    li t0, {peer_gone}
    beq a0, t0, .Lsh_grant_peer_gone
    li t0, {invalid_cap}
    beq a0, t0, .Lsh_grant_invalid_cap
    j .Lsh_grant_invalid
.Lsh_grant_target_next:
    addi s7, s7, 1
    j .Lsh_grant_target_scan
.Lsh_grant_success:
    mv s9, a0
    la a0, .Lsh_grant_success_text
    jal ra, .Lsh_puts
    addi a0, s9, 48
    jal ra, .Lsh_putc
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_grant_target_error:
    la a0, .Lsh_grant_target_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_grant_denied:
    la a0, .Lsh_grant_denied_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_grant_full:
    la a0, .Lsh_grant_full_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_grant_peer_gone:
    la a0, .Lsh_grant_peer_gone_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_grant_invalid_cap:
    la a0, .Lsh_grant_invalid_cap_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_grant_invalid:
    la a0, .Lsh_grant_invalid_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_grant_usage:
    la a0, .Lsh_grant_usage_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_grant_bad_rights:
    la a0, .Lsh_grant_bad_rights_text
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
    lw t0, 48(s2)
    li t1, -1
    beq t0, t1, .Lsh_ps_hart_unassigned
    addi a0, t0, 48
    j .Lsh_ps_hart_print
.Lsh_ps_hart_unassigned:
    li a0, 45
.Lsh_ps_hart_print:
    jal ra, .Lsh_putc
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
.Lsh_fault_mem:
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
.Lsh_fault_cap:
    li a0, 1
    li a1, 0
    li a7, {send}
    ecall
    li t0, {permission_denied}
    beq a0, t0, .Lsh_fault_cap_denied
    la a0, .Lsh_fault_cap_unexpected_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_fault_cap_denied:
    la a0, .Lsh_fault_cap_denied_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_fault_spin:
    li s4, {worker_spin}
    li s5, 0
    jal ra, .Lsh_worker_request
    bnez a1, .Lsh_fail
    la a0, .Lsh_fault_spin_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_led_on:
    li s4, {gpio_set_high}
    j .Lsh_led_stop_before_gpio
.Lsh_led_off:
    li s4, {gpio_set_low}
    j .Lsh_led_stop_before_gpio
.Lsh_led_toggle:
    li s4, {gpio_toggle}
    j .Lsh_led_stop_before_gpio
.Lsh_led_status:
    li s4, {gpio_get_state}
    j .Lsh_led_request
.Lsh_led_blink_off:
    li s4, {worker_stop}
    li s5, 0
    jal ra, .Lsh_worker_request
    bnez a1, .Lsh_fail
    li s4, {gpio_set_low}
    j .Lsh_led_request
.Lsh_led_blink_parse:
    mv a0, s0
    addi a0, a0, 10
    jal ra, .Lsh_parse_decimal
    beqz a0, .Lsh_bad_blink
    li t0, 50
    bltu a1, t0, .Lsh_bad_blink
    li t0, 5000
    bltu t0, a1, .Lsh_bad_blink
    lbu t0, 0(a2)
    bnez t0, .Lsh_bad_blink
    mv s5, a1
    li s4, {worker_blink}
    jal ra, .Lsh_worker_request
    bnez a1, .Lsh_bad_blink
    la a0, .Lsh_led_blink_started_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_bad_blink:
    la a0, .Lsh_bad_blink_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_led_stop_before_gpio:
    mv s6, s4
    li s4, {worker_stop}
    li s5, 0
    jal ra, .Lsh_worker_request
    bnez a1, .Lsh_fail
    mv s4, s6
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
    j .Lsh_done
.Lsh_storage_list:
    li s4, {storage_list}
    li s6, 0
    mv s5, s0
    j .Lsh_storage_start
.Lsh_storage_dmesg:
    li s4, {storage_dmesg}
    li s6, 0
    mv s5, s0
    j .Lsh_storage_start
.Lsh_storage_cat:
    li s4, {storage_cat}
    li t0, 4
    j .Lsh_storage_argument
.Lsh_storage_write:
    li s4, {storage_write}
    li t0, 6
    j .Lsh_storage_argument
.Lsh_storage_remove:
    li s4, {storage_remove}
    li t0, 3
.Lsh_storage_argument:
    bgeu t0, s1, .Lsh_storage_usage
    add s5, s0, t0
    sub s6, s1, t0
.Lsh_storage_start:
    li a1, {storage_begin}
    mv a2, s4
    mv a3, s6
    jal ra, .Lsh_storage_rpc
    bnez a0, .Lsh_storage_ipc_error
    bnez a1, .Lsh_storage_status_error
    li s7, 0
.Lsh_storage_append:
    bgeu s7, s6, .Lsh_storage_execute
    li s8, 0
    li s9, 0
.Lsh_storage_pack:
    add t0, s5, s7
    lbu t1, 0(t0)
    slli t0, s9, 3
    sll t1, t1, t0
    or s8, s8, t1
    addi s9, s9, 1
    addi s7, s7, 1
    bgeu s7, s6, .Lsh_storage_send_chunk
    li t0, {word_bytes}
    bltu s9, t0, .Lsh_storage_pack
.Lsh_storage_send_chunk:
    li a1, {storage_append}
    mv a2, s8
    mv a3, s9
    jal ra, .Lsh_storage_rpc
    bnez a0, .Lsh_storage_ipc_error
    bnez a1, .Lsh_storage_status_error
    j .Lsh_storage_append
.Lsh_storage_execute:
    li a1, {storage_execute}
    li a2, 0
    li a3, 0
    jal ra, .Lsh_storage_rpc
    bnez a0, .Lsh_storage_ipc_error
    bnez a1, .Lsh_storage_status_error
    li t0, {storage_write}
    beq s4, t0, .Lsh_storage_success
    li t0, {storage_remove}
    beq s4, t0, .Lsh_storage_success
.Lsh_storage_read:
    li a1, {storage_read}
    li a2, 0
    li a3, 0
    jal ra, .Lsh_storage_rpc
    bnez a0, .Lsh_storage_ipc_error
    bnez a1, .Lsh_storage_status_error
    beqz a3, .Lsh_storage_read_done
    li t0, {word_bytes}
    bgtu a3, t0, .Lsh_storage_ipc_error
    mv s8, a2
    mv s9, a3
    li a0, 0
    li a1, {write}
    mv a2, s8
    mv a3, s9
    li a4, 0
    li a7, {send}
    ecall
    bnez a0, .Lsh_fail
    li a0, 0
    li a7, {recv}
    ecall
    bnez a0, .Lsh_fail
    bnez a1, .Lsh_fail
    bne a2, s9, .Lsh_fail
    j .Lsh_storage_read
.Lsh_storage_read_done:
    li t0, {storage_cat}
    bne s4, t0, .Lsh_done
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_storage_success:
    la a0, .Lsh_storage_ok_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_storage_usage:
    la a0, .Lsh_storage_usage_text
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_storage_status_error:
    li t0, 2
    beq a1, t0, .Lsh_storage_not_found
    li t0, 3
    beq a1, t0, .Lsh_storage_full
    li t0, 1
    beq a1, t0, .Lsh_storage_invalid
    la a0, .Lsh_storage_backend_text
    j .Lsh_storage_report
.Lsh_storage_not_found:
    la a0, .Lsh_storage_not_found_text
    j .Lsh_storage_report
.Lsh_storage_full:
    la a0, .Lsh_storage_full_text
    j .Lsh_storage_report
.Lsh_storage_invalid:
    la a0, .Lsh_storage_invalid_text
    j .Lsh_storage_report
.Lsh_storage_ipc_error:
    la a0, .Lsh_storage_ipc_text
.Lsh_storage_report:
    jal ra, .Lsh_puts
    j .Lsh_done
.Lsh_storage_rpc:
    li a0, 8
    li a4, 0
    li a5, 1000
    li a7, {send_timeout}
    ecall
    bnez a0, .Lsh_storage_rpc_return
    li a0, 8
    li a1, 1000
    li a7, {recv_timeout}
    ecall
    li t0, 8
    bne a0, t0, .Lsh_storage_rpc_return
    li a0, 0
.Lsh_storage_rpc_return:
    ret
.Lsh_log_event:
    addi sp, sp, -16
    REG_STORE ra, 0, sp
    li a1, {storage_log}
    li a3, 0
    jal ra, .Lsh_storage_rpc
    bnez a0, .Lsh_log_error
    beqz a1, .Lsh_log_return
.Lsh_log_error:
    la a0, .Lsh_storage_log_error_text
    jal ra, .Lsh_puts
.Lsh_log_return:
    REG_LOAD ra, 0, sp
    addi sp, sp, 16
    ret
.Lsh_worker_request:
    li a0, 7
    mv a1, s4
    mv a2, s5
    li a7, {send}
    ecall
    bnez a0, .Lsh_fail
    li a0, 7
    li a7, {recv}
    ecall
    li t0, 7
    bne a0, t0, .Lsh_fail
    ret
.Lsh_done:
    li s1, 0
    li s6, 0
    j .Lsh_prompt
.Lsh_fail:
    li a0, 1
    li a7, {exit}
    ecall
    unimp

.Lsh_print_field:
    addi sp, sp, -16
    REG_STORE ra, 0, sp
    REG_STORE s5, 1, sp
    mv s5, a1
    jal ra, .Lsh_puts
    mv a0, s2
    add a0, a0, s5
    jal ra, .Lsh_print_u64
    la a0, .Lsh_newline_text
    jal ra, .Lsh_puts
    REG_LOAD s5, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 16
    ret
.Lsh_print_u64:
    mv t0, a0
    .if {word_bytes} == 8
    ld a0, 0(t0)
    srli a1, a0, 32
    .else
    lw a0, 0(t0)
    lw a1, 4(t0)
    .endif
    j .Lsh_hex64
.Lsh_print_rights:
    addi sp, sp, -32
    REG_STORE ra, 0, sp
    REG_STORE s5, 1, sp
    REG_STORE s6, 2, sp
    mv s5, a0
    li s6, 0
    andi t0, s5, 1
    beqz t0, .Lsh_rights_recv
    la a0, .Lsh_right_send
    jal ra, .Lsh_rights_item
.Lsh_rights_recv:
    andi t0, s5, 2
    beqz t0, .Lsh_rights_irq
    la a0, .Lsh_right_recv
    jal ra, .Lsh_rights_item
.Lsh_rights_irq:
    andi t0, s5, 4
    beqz t0, .Lsh_rights_sysinfo
    la a0, .Lsh_right_irq
    jal ra, .Lsh_rights_item
.Lsh_rights_sysinfo:
    andi t0, s5, 8
    beqz t0, .Lsh_rights_grant
    la a0, .Lsh_right_sysinfo
    jal ra, .Lsh_rights_item
.Lsh_rights_grant:
    andi t0, s5, 16
    beqz t0, .Lsh_rights_reboot
    la a0, .Lsh_right_grant
    jal ra, .Lsh_rights_item
.Lsh_rights_reboot:
    andi t0, s5, 32
    beqz t0, .Lsh_rights_done
    la a0, .Lsh_right_reboot
    jal ra, .Lsh_rights_item
.Lsh_rights_done:
    bnez s6, .Lsh_rights_restore
    li a0, 45
    jal ra, .Lsh_putc
.Lsh_rights_restore:
    REG_LOAD s6, 2, sp
    REG_LOAD s5, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 32
    ret
.Lsh_rights_item:
    addi sp, sp, -16
    REG_STORE ra, 0, sp
    REG_STORE s7, 1, sp
    mv s7, a0
    beqz s6, .Lsh_rights_item_first
    li a0, 124
    jal ra, .Lsh_putc
.Lsh_rights_item_first:
    li s6, 1
    mv a0, s7
    jal ra, .Lsh_puts
    REG_LOAD s7, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 16
    ret

.Lsh_starts_with:
    lbu t0, 0(a1)
    beqz t0, .Lsh_starts_with_yes
    lbu t1, 0(a0)
    bne t0, t1, .Lsh_starts_with_no
    addi a0, a0, 1
    addi a1, a1, 1
    j .Lsh_starts_with
.Lsh_starts_with_yes:
    li a0, 1
    ret
.Lsh_starts_with_no:
    li a0, 0
    ret
.Lsh_parse_decimal:
    mv t0, a0
    li t1, 0
    li t2, 0
    li t4, 10
.Lsh_parse_decimal_digit:
    lbu t3, 0(t0)
    beqz t3, .Lsh_parse_decimal_done
    li t5, 32
    beq t3, t5, .Lsh_parse_decimal_done
    addi t3, t3, -48
    li t5, 9
    bgtu t3, t5, .Lsh_parse_decimal_invalid
    mulhu t5, t1, t4
    bnez t5, .Lsh_parse_decimal_invalid
    mul t5, t1, t4
    add t1, t5, t3
    bltu t1, t5, .Lsh_parse_decimal_invalid
    addi t2, t2, 1
    addi t0, t0, 1
    j .Lsh_parse_decimal_digit
.Lsh_parse_decimal_done:
    beqz t2, .Lsh_parse_decimal_invalid
    li a0, 1
    mv a1, t1
    mv a2, t0
    ret
.Lsh_parse_decimal_invalid:
    li a0, 0
    ret
.Lsh_right_token:
    mv t0, a0
    mv t1, a1
.Lsh_right_token_compare:
    lbu t2, 0(t1)
    beqz t2, .Lsh_right_token_end
    lbu t3, 0(t0)
    bne t2, t3, .Lsh_right_token_no
    addi t0, t0, 1
    addi t1, t1, 1
    j .Lsh_right_token_compare
.Lsh_right_token_end:
    lbu t2, 0(t0)
    beqz t2, .Lsh_right_token_yes
    li t3, 124
    bne t2, t3, .Lsh_right_token_no
    addi t0, t0, 1
.Lsh_right_token_yes:
    li a0, 1
    mv a1, t0
    ret
.Lsh_right_token_no:
    li a0, 0
    ret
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
.Lsh_print_u32:
    addi sp, sp, -64
    REG_STORE ra, 0, sp
    REG_STORE s8, 1, sp
    REG_STORE s9, 2, sp
    mv s8, a0
    li s9, 0
.Lsh_print_u32_digit:
    li t0, 10
    remu t1, s8, t0
    divu s8, s8, t0
    addi t1, t1, 48
    addi t2, sp, 32
    add t2, t2, s9
    sb t1, 0(t2)
    addi s9, s9, 1
    bnez s8, .Lsh_print_u32_digit
.Lsh_print_u32_next:
    addi s9, s9, -1
    addi t2, sp, 32
    add t2, t2, s9
    lbu a0, 0(t2)
    jal ra, .Lsh_putc
    bnez s9, .Lsh_print_u32_next
    REG_LOAD s9, 2, sp
    REG_LOAD s8, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 64
    ret
.Lsh_print_two_digits:
    addi sp, sp, -32
    REG_STORE ra, 0, sp
    REG_STORE s8, 1, sp
    REG_STORE s9, 2, sp
    li t0, 10
    divu s8, a0, t0
    remu s9, a0, t0
    addi a0, s8, 48
    jal ra, .Lsh_putc
    addi a0, s9, 48
    jal ra, .Lsh_putc
    REG_LOAD s9, 2, sp
    REG_LOAD s8, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 32
    ret
.Lsh_print_three_digits:
    addi sp, sp, -32
    REG_STORE ra, 0, sp
    REG_STORE s8, 1, sp
    REG_STORE s9, 2, sp
    li t0, 100
    divu s8, a0, t0
    remu s9, a0, t0
    addi a0, s8, 48
    jal ra, .Lsh_putc
    mv a0, s9
    jal ra, .Lsh_print_two_digits
    REG_LOAD s9, 2, sp
    REG_LOAD s8, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 32
    ret
.Lsh_hex_byte:
    addi sp, sp, -32
    REG_STORE ra, 0, sp
    REG_STORE s8, 1, sp
    mv s8, a0
    srli a0, s8, 4
    andi a0, a0, 15
    jal ra, .Lsh_hex_nibble
    andi a0, s8, 15
    jal ra, .Lsh_hex_nibble
    REG_LOAD s8, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 32
    ret
.Lsh_hex_nibble:
    li t0, 10
    bltu a0, t0, .Lsh_hex_nibble_decimal
    addi a0, a0, 55
    j .Lsh_putc
.Lsh_hex_nibble_decimal:
    addi a0, a0, 48
    j .Lsh_putc
.Lsh_puts:
    addi sp, sp, -48
    REG_STORE ra, 0, sp
    REG_STORE s5, 1, sp
    REG_STORE s6, 2, sp
    REG_STORE s11, 3, sp
    mv s11, a0
.Lsh_puts_block:
    li s5, 0
    li s6, 0
.Lsh_puts_next:
    lbu t0, 0(s11)
    beqz t0, .Lsh_puts_send
    slli t1, s6, 3
    sll t0, t0, t1
    or s5, s5, t0
    addi s11, s11, 1
    addi s6, s6, 1
    li t1, {word_bytes}
    bltu s6, t1, .Lsh_puts_next
.Lsh_puts_send:
    beqz s6, .Lsh_puts_done
    li a0, 0
    li a1, {write}
    mv a2, s5
    mv a3, s6
    li a4, 0
    li a7, {send}
    ecall
    bnez a0, .Lsh_fail
    li a0, 0
    li a7, {recv}
    ecall
    bnez a0, .Lsh_fail
    bnez a1, .Lsh_fail
    bne a2, s6, .Lsh_fail
    j .Lsh_puts_block
.Lsh_puts_done:
    REG_LOAD s11, 3, sp
    REG_LOAD s6, 2, sp
    REG_LOAD s5, 1, sp
    REG_LOAD ra, 0, sp
    addi sp, sp, 48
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

.Lsh_prompt_text:
    .byte 27
    .ascii "[36mkestrel>"
    .byte 27
    .asciz "[0m "
.Lsh_banner_text: .asciz "Kestrel Microkernel v0.1.0 | RISC-V SMP | PMP Isolation\r\n"
.Lsh_clear_screen_text:
    .byte 27
    .ascii "[2J"
    .byte 27
    .asciz "[H"
.Lsh_redraw_prefix:
    .byte 13
    .byte 27
    .asciz "[2K"
.Lsh_cancel_text: .asciz "^C\r\n"
.Lsh_newline_text: .asciz "\r\n"
.Lsh_erase: .asciz "\b \b"
.Lsh_help_cmd: .asciz "help"
.Lsh_help_prefix: .asciz "help "
.Lsh_clear_cmd: .asciz "clear"
.Lsh_ps_cmd: .asciz "ps"
.Lsh_ticks_cmd: .asciz "ticks"
.Lsh_uptime_cmd: .asciz "uptime"
.Lsh_mon_cmd: .asciz "mon"
.Lsh_mon_prefix: .asciz "mon "
.Lsh_fault_cmd: .asciz "fault"
.Lsh_fault_mem_cmd: .asciz "fault mem"
.Lsh_fault_cap_cmd: .asciz "fault cap"
.Lsh_fault_spin_cmd: .asciz "fault spin"
.Lsh_led_on_cmd: .asciz "led on"
.Lsh_led_off_cmd: .asciz "led off"
.Lsh_led_toggle_cmd: .asciz "led toggle"
.Lsh_led_status_cmd: .asciz "led status"
.Lsh_led_blink_off_cmd: .asciz "led blink off"
.Lsh_led_blink_prefix: .asciz "led blink "
.Lsh_grant_cmd: .asciz "grant"
.Lsh_grant_prefix: .asciz "grant "
.Lsh_sysinfo_cmd: .asciz "sysinfo"
.Lsh_caps_cmd: .asciz "caps"
.Lsh_caps_prefix: .asciz "caps "
.Lsh_pmp_cmd: .asciz "pmp"
.Lsh_pmp_prefix: .asciz "pmp "
.Lsh_bootsel_cmd: .asciz "bootsel"
.Lsh_i2c_scan_cmd: .asciz "i2c scan"
.Lsh_bench_cmd: .asciz "bench ipc"
.Lsh_bench_prefix: .asciz "bench ipc "
.Lsh_stress_cmd: .asciz "stress smp"
.Lsh_stress_prefix: .asciz "stress smp "
.Lsh_ls_cmd: .asciz "ls"
.Lsh_dmesg_cmd: .asciz "dmesg"
.Lsh_cat_cmd: .asciz "cat"
.Lsh_cat_prefix: .asciz "cat "
.Lsh_write_cmd: .asciz "write"
.Lsh_write_prefix: .asciz "write "
.Lsh_rm_cmd: .asciz "rm"
.Lsh_rm_prefix: .asciz "rm "
.Lsh_sleep_cmd: .asciz "sleep"
.Lsh_sleep_prefix: .asciz "sleep "
.Lsh_help_header: .asciz "COMANDO                       DESCRIPCIÓN\r\n"
.Lsh_help_system: .asciz "\r\n[SISTEMA]\r\nhelp                          Muestra esta ayuda\r\nclear                         Limpia la pantalla\r\nps                            Lista tareas y hart\r\nticks                         Muestra ticks monotónicos\r\nuptime                        Muestra tiempo y carga media\r\nmon [segundos]                Monitoriza carga por hart/tarea\r\nsleep <ms>                    Espera sin bloquear otras tareas\r\nsysinfo                       Muestra la plataforma\r\nls                            Lists RAM files\r\ncat <name>                    Reads a RAM file\r\nwrite <name> <text>           Writes a RAM file\r\nrm <name>                     Removes a RAM file\r\ndmesg                         Displays the event log\r\n"
.Lsh_help_security: .asciz "\r\n[SEGURIDAD Y CAPACIDADES]\r\ncaps [task_id]                Inspecciona un CSpace\r\npmp [task_id]                 Inspecciona regiones PMP\r\ngrant <slot> <task> <rights>  Delega derechos atenuados\r\n"
.Lsh_help_fault: .asciz "\r\n[PRUEBAS DE FALLO]\r\nfault [mem|cap|spin]          Demuestra aislamiento y preempción\r\nbench ipc [N]                 Measures IPC round trips\r\nstress smp [N]                Exercises IPC and scheduling\r\n"
.Lsh_help_hardware: .asciz "\r\n[HARDWARE]\r\nled on|off|toggle             Controla el LED\r\nled status                    Consulta el LED\r\nled blink <ms>|blink off      Parpadeo periódico\r\ni2c scan                      Busca dispositivos I2C\r\nbootsel                       Reinicia al cargador USB\r\n"
.Lsh_help_footer: .asciz "\r\nLas flechas navegan el historial; Tab completa comandos.\r\n"
.Lsh_help_usage_label: .asciz "Uso: "
.Lsh_help_description_label: .asciz "Descripción: "
.Lsh_help_examples_label: .asciz "Ejemplos:\r\n  "
.Lsh_help_line_end: .asciz "\r\n"
.Lsh_help_unknown_text: .asciz "Comando desconocido; ejecuta help\r\n"
.Lsh_led_on_text: .asciz "LED on\r\n"
.Lsh_led_off_text: .asciz "LED off\r\n"
.Lsh_led_blink_started_text: .asciz "LED blink started\r\n"
.Lsh_bad_blink_text: .asciz "invalid blink interval (50..5000 ms)\r\n"
.Lsh_long_text: .asciz "line too long\r\n"
.Lsh_unknown_text: .asciz "unknown command\r\n"
.Lsh_bad_sleep_text: .asciz "invalid sleep duration\r\n"
.Lsh_task_invalid_text: .asciz "invalid task id\r\n"
.Lsh_task_missing_text: .asciz "task slot not found\r\n"
.Lsh_fault_cap_denied_text: .asciz "fault cap: ERR_PERMISSION_DENIED\r\n"
.Lsh_fault_cap_unexpected_text: .asciz "fault cap: expected permission denial\r\n"
.Lsh_fault_spin_text: .asciz "fault spin started\r\n"
.Lsh_grant_success_text: .asciz "capability delegated, handle "
.Lsh_grant_usage_text: .asciz "usage: grant <slot> <target_task_id> <rights>\r\n"
.Lsh_grant_bad_rights_text: .asciz "invalid grant rights\r\n"
.Lsh_grant_target_text: .asciz "grant target has no local SEND endpoint\r\n"
.Lsh_grant_denied_text: .asciz "grant denied: ERR_PERMISSION_DENIED\r\n"
.Lsh_grant_full_text: .asciz "grant failed: CAP_SPACE_FULL\r\n"
.Lsh_grant_peer_gone_text: .asciz "grant failed: PEER_GONE\r\n"
.Lsh_grant_invalid_cap_text: .asciz "grant failed: ERR_INVALID_CAP\r\n"
.Lsh_grant_invalid_text: .asciz "grant failed: INVALID\r\n"
.Lsh_overrun: .asciz "\r\nUART RX overrun\r\n"
.Lsh_storage_ok_text: .asciz "OK\r\n"
.Lsh_storage_usage_text: .asciz "usage: ls | cat <name> | write <name> <text> | rm <name> | dmesg\r\n"
.Lsh_storage_not_found_text: .asciz "storage: file not found\r\n"
.Lsh_storage_full_text: .asciz "storage: file table full\r\n"
.Lsh_storage_invalid_text: .asciz "storage: invalid name, text, or length\r\n"
.Lsh_storage_backend_text: .asciz "storage: backend error\r\n"
.Lsh_storage_ipc_text: .asciz "storage: IPC error or timeout\r\n"
.Lsh_storage_log_error_text: .asciz "storage: event log failed\r\n"
.Lsh_ticks_text: .asciz "ticks 0x"
.Lsh_uptime_label: .asciz "Uptime: "
.Lsh_cpu_active_text: .asciz "CPU active: "
.Lsh_hart0_label: .asciz "H0 "
.Lsh_hart1_label: .asciz " H1 "
.Lsh_average_label: .asciz " AVG "
.Lsh_mon_start_text: .asciz "monitoring; press q or Ctrl+C to stop\r\n"
.Lsh_mon_usage_text: .asciz "usage: mon [segundos] (1..10)\r\n"
.Lsh_mon_header_text: .asciz "MONITOR sample\r\n"
.Lsh_mon_hart0_text: .asciz "Hart 0 active="
.Lsh_mon_hart1_text: .asciz "Hart 1 active="
.Lsh_mon_idle_text: .asciz "% idle="
.Lsh_mon_task_text: .asciz "TASK "
.Lsh_mon_ticks_text: .asciz " ticks="
.Lsh_mon_complete_text: .asciz "monitor complete\r\n"
.Lsh_mon_cancel_text: .asciz "monitor stopped\r\n"
.Lsh_i2c_header_text: .asciz "I2C scan\r\nADDRESS\r\n"
.Lsh_i2c_address_prefix: .asciz "0x"
.Lsh_i2c_empty_text: .asciz "No I2C devices found\r\n"
.Lsh_i2c_error_text: .asciz "i2c scan failed\r\n"
.Lsh_i2c_timeout_text: .asciz "i2c scan failed: controller timeout at 0x"
.Lsh_i2c_abort_text: .asciz "i2c scan failed: controller abort at 0x"
.Lsh_exchange_usage_text: .asciz "usage: bench ipc [N] | stress smp [N] (1..5000)\r\n"
.Lsh_exchange_count_text: .asciz "shell iterations: "
.Lsh_exchange_worker_text: .asciz "\r\nworker acknowledged: "
.Lsh_exchange_elapsed_text: .asciz "\r\nelapsed us: "
.Lsh_exchange_mean_text: .asciz "\r\nmean round-trip us: "
.Lsh_exchange_errors_text: .asciz "\r\nintegrity errors: "
.Lsh_exchange_timeouts_text: .asciz "\r\ntimeouts: "
.Lsh_exchange_harts_text: .asciz "\r\nobserved hart mask: "
.Lsh_exchange_ok_text: .asciz "\r\nstatus: OK\r\n"
.Lsh_exchange_bad_text: .asciz "\r\nstatus: FAILED\r\n"
.Lsh_exchange_inconclusive_text: .asciz "\r\nstatus: INCONCLUSIVE (both harts not observed concurrently)\r\n"
.Lsh_before_text: .asciz "before 0x"
.Lsh_after_text: .asciz "after  0x"
.Lsh_ps_header: .asciz "ID STATE HART PRIORITY(hex) TICKS(hex)\r\n"
.Lsh_ready: .asciz "Ready"
.Lsh_running:
    .byte 27
    .ascii "[32mRunning"
    .byte 27
    .asciz "[0m"
.Lsh_blocked: .asciz "Blocked"
.Lsh_terminated:
    .byte 27
    .ascii "[31mTerminated"
    .byte 27
    .asciz "[0m"
.Lsh_fault_text: .asciz "fault task Terminated\r\n"
.Lsh_sysinfo_header: .asciz "FIELD       VALUE\r\n"
.Lsh_arch_label: .asciz "ARCH        "
.Lsh_platform_label: .asciz "PLATFORM    "
.Lsh_pmp_mode_label: .asciz "PMP         "
.Lsh_timer_label: .asciz "TIMER_HZ    "
.Lsh_max_tasks_label: .asciz "MAX_TASKS   "
.Lsh_abi_version_label: .asciz "ABI_VERSION "
.Lsh_shell_version_label: .asciz "SHELL_VER   "
.Lsh_harts_label: .asciz "Harts: "
.Lsh_harts_active_text: .asciz " active\r\n"
.Lsh_rv32_text: .asciz "RV32"
.Lsh_rv64_text: .asciz "RV64"
.Lsh_qemu_text: .asciz "QEMU"
.Lsh_rp2350_text: .asciz "RP2350"
.Lsh_tor_text: .asciz "TOR"
.Lsh_napot_text: .asciz "NAPOT"
.Lsh_napot32_text: .asciz "NAPOT-32B"
.Lsh_caps_header: .asciz "SLOT OBJECT      TARGET           RIGHTS\r\n"
.Lsh_task_label: .asciz "TASK "
.Lsh_column_space: .asciz " "
.Lsh_cap_endpoint_text: .asciz "Endpoint    "
.Lsh_cap_irq_text: .asciz "IRQ         "
.Lsh_cap_sysinfo_text: .asciz "SysInfo     "
.Lsh_cap_fault_text: .asciz "Fault       "
.Lsh_right_send: .asciz "SEND"
.Lsh_right_recv: .asciz "RECV"
.Lsh_right_irq: .asciz "IRQ_CLAIM"
.Lsh_right_sysinfo: .asciz "SYSINFO"
.Lsh_right_grant: .asciz "GRANT"
.Lsh_right_reboot: .asciz "REBOOT"
.Lsh_pmp_header: .asciz "IDX BASE             SIZE             MODE       PERMS\r\n"
.Lsh_perm_rx_text: .asciz "R-X"
.Lsh_perm_rw_text: .asciz "RW-"
.Lsh_perm_none_text: .asciz "---"
.Lsh_bootsel_unsupported_text: .asciz "BOOTSEL unsupported on this platform\r\n"
.Lsh_completion_text: .asciz "Commands: help clear ps ticks uptime mon sleep fault sysinfo caps pmp bootsel grant led i2c scan bench ipc stress smp ls cat write rm dmesg\r\n"
.Lsh_help_completion_text: .asciz "Help: help clear ps ticks sleep sysinfo uptime mon caps pmp grant fault led i2c bench stress ls cat write rm dmesg bootsel\r\n"
.Lsh_completion_list:
    .asciz "help"
    .asciz "clear"
    .asciz "ps"
    .asciz "ticks"
    .asciz "uptime"
    .asciz "mon"
    .asciz "sleep"
    .asciz "fault"
    .asciz "sysinfo"
    .asciz "caps"
    .asciz "pmp"
    .asciz "bootsel"
    .asciz "grant"
    .asciz "led"
    .asciz "i2c scan"
    .asciz "bench ipc"
    .asciz "stress smp"
    .asciz "ls"
    .asciz "cat"
    .asciz "write"
    .asciz "rm"
    .asciz "dmesg"
    .byte 0
.Lsh_help_completion_list:
    .asciz "help"
    .asciz "clear"
    .asciz "ps"
    .asciz "ticks"
    .asciz "sleep"
    .asciz "sysinfo"
    .asciz "uptime"
    .asciz "mon"
    .asciz "caps"
    .asciz "pmp"
    .asciz "grant"
    .asciz "fault"
    .asciz "led"
    .asciz "i2c"
    .asciz "bench"
    .asciz "stress"
    .asciz "ls"
    .asciz "cat"
    .asciz "write"
    .asciz "rm"
    .asciz "dmesg"
    .asciz "bootsel"
    .byte 0
    .option pop
"#,
    send = const crate::user::SYS_SEND,
    recv = const crate::user::SYS_RECV,
    recv_timeout = const crate::user::SYS_RECV_TIMEOUT,
    send_timeout = const crate::user::SYS_SEND_TIMEOUT,
    yield_sys = const crate::user::SYS_YIELD,
    exit = const crate::user::SYS_EXIT,
    sleep = const crate::user::SYS_SLEEP_MS,
    get_ticks = const crate::user::SYS_GET_TICKS,
    task_info = const crate::user::SYS_TASK_INFO,
    sysinfo = const crate::user::SYS_SYSINFO,
    cap_info = const crate::user::SYS_CAP_INFO,
    pmp_info = const crate::user::SYS_PMP_INFO,
    bootsel = const crate::user::SYS_BOOTSEL,
    grant = const crate::user::SYS_CAP_GRANT,
    read = const crate::user_uart::CMD_UART_READ,
    write = const crate::user_uart::CMD_UART_WRITE,
    poll_read = const crate::user_uart::CMD_UART_POLL_READ,
    max_tasks = const crate::task::MAX_TASKS,
    max_caps = const crate::cap::MAX_CAPS_PER_TASK,
    max_pmp = const crate::pmp::MAX_PMP_REGIONS,
    word_bytes = const core::mem::size_of::<usize>(),
    permission_denied = const crate::ipc::ERR_PERMISSION_DENIED,
    invalid_cap = const crate::ipc::ERR_INVALID_CAP,
    cap_space_full = const crate::ipc::CAP_SPACE_FULL,
    peer_gone = const crate::ipc::PEER_GONE,
    timed_out = const crate::ipc::TIMED_OUT,
    worker_blink = const crate::user_gpio::CMD_WORKER_BLINK,
    worker_stop = const crate::user_gpio::CMD_WORKER_STOP,
    worker_spin = const crate::user_gpio::CMD_WORKER_SPIN,
    worker_bench = const crate::user_gpio::CMD_WORKER_BENCH,
    worker_stress = const crate::user_gpio::CMD_WORKER_STRESS,
    i2c_scan = const crate::user_i2c::I2C_OP_SCAN,
    i2c_timeout = const crate::user_i2c::I2C_TIMEOUT,
    storage_begin = const crate::user_storage::BEGIN,
    storage_append = const crate::user_storage::APPEND,
    storage_execute = const crate::user_storage::EXECUTE,
    storage_read = const crate::user_storage::READ,
    storage_log = const crate::user_storage::LOG,
    storage_list = const crate::user_storage::LIST,
    storage_cat = const crate::user_storage::CAT,
    storage_write = const crate::user_storage::WRITE,
    storage_remove = const crate::user_storage::REMOVE,
    storage_dmesg = const crate::user_storage::DMESG,
    log_bench = const crate::user_storage::LOG_BENCH,
    log_stress = const crate::user_storage::LOG_STRESS,
    log_i2c = const crate::user_storage::LOG_I2C,
    gpio_set_high = const crate::user_gpio::CMD_GPIO_SET_HIGH,
    gpio_set_low = const crate::user_gpio::CMD_GPIO_SET_LOW,
    gpio_toggle = const crate::user_gpio::CMD_GPIO_TOGGLE,
    gpio_get_state = const crate::user_gpio::CMD_GPIO_GET_STATE,
);

#[link_section = ".user.text"]
fn div_rem_u64(numerator: u64, denominator: u64) -> (u64, u64) {
    let mut quotient = 0;
    let mut remainder = 0;
    let mut bit = 64;
    while bit != 0 {
        bit -= 1;
        remainder = (remainder << 1) | ((numerator >> bit) & 1);
        if remainder >= denominator {
            remainder -= denominator;
            quotient |= 1u64 << bit;
        }
    }
    (quotient, remainder)
}

#[repr(C)]
struct BenchTimes {
    start: u64,
    end: u64,
    frequency: u64,
    count: u32,
    elapsed_us: u32,
    mean_us: u32,
}

#[link_section = ".user.text"]
#[no_mangle]
extern "C" fn bench_times(data: &mut BenchTimes) {
    let ticks = data.end - data.start;
    let (elapsed, _) = div_rem_u64(ticks * 1_000_000, data.frequency);
    data.elapsed_us = if elapsed > i32::MAX as u64 {
        i32::MAX as u32
    } else {
        elapsed as u32
    };
    data.mean_us = if data.count == 0 {
        0
    } else {
        let mean = div_rem_u64(elapsed, data.count as u64).0;
        if mean > i32::MAX as u64 {
            i32::MAX as u32
        } else {
            mean as u32
        }
    };
}

#[link_section = ".user.text"]
#[no_mangle]
pub extern "C" fn uptime_components(ticks: u64, frequency_hz: u64) -> u64 {
    if frequency_hz == 0 {
        return 0;
    }
    let (elapsed_seconds, remainder) = div_rem_u64(ticks, frequency_hz);
    let (milliseconds, _) = div_rem_u64(remainder * 1000, frequency_hz);
    let (mut hours, seconds_remainder) = div_rem_u64(elapsed_seconds, 3600);
    if hours > u32::MAX as u64 {
        hours = u32::MAX as u64;
    }
    let (minutes, seconds) = div_rem_u64(seconds_remainder, 60);
    (hours << 32) | (minutes << 26) | (seconds << 20) | milliseconds
}

#[link_section = ".user.text"]
#[no_mangle]
pub extern "C" fn active_percentage(total_ticks: u64, idle_ticks: u64) -> u64 {
    if total_ticks == 0 {
        return 0;
    }
    let active_ticks = total_ticks.saturating_sub(idle_ticks);
    let distance_to_next_percent = total_ticks - active_ticks;
    let mut remainder = 0;
    let mut percent = 0;
    let mut step = 0;
    while step < 100 {
        if remainder >= distance_to_next_percent {
            remainder -= distance_to_next_percent;
            percent += 1;
        } else {
            remainder += active_ticks;
        }
        step += 1;
    }
    percent
}

#[cfg(test)]
#[test_case]
fn uptime_components_use_integer_hours_minutes_seconds_and_milliseconds() {
    let expected = (1u64 << 32) | (1u64 << 26) | (1u64 << 20) | 234;
    assert_eq!(uptime_components(3_661_234_000, 1_000_000), expected);
}

#[cfg(test)]
#[test_case]
fn active_percentage_handles_idle_active_and_empty_harts() {
    assert_eq!(active_percentage(0, 0), 0);
    assert_eq!(active_percentage(100, 100), 0);
    assert_eq!(active_percentage(100, 75), 25);
    assert_eq!(active_percentage(100, 0), 100);
}

extern "C" {
    pub fn shell_task();
    pub fn fault_task();
}
