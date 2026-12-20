use core::arch::global_asm;

#[cfg(feature = "platform-rp2350")]
global_asm!(
    r#"
    .section .start_block,"a"
    .balign 4
    .word 0xffffded3
    .byte 0x42, 1
    .short 0x1101
    .byte 0x44, 3
    .short 0
    .word _flash_start
    .word _stack_top
    .byte 0xff
    .short 4
    .byte 0
    .word 0
    .word 0xab123579

    .section .flash.text,"ax"
    .global _flash_start
_flash_start:
    .option push
    .option norelax
    la t0, _ram_image_load
    la t1, _ram_image_start
    la t2, _ram_image_end
1:
    bgeu t1, t2, 2f
    lbu t3, 0(t0)
    sb t3, 0(t1)
    addi t0, t0, 1
    addi t1, t1, 1
    j 1b
2:
    fence.i
    la t0, _start
    jr t0
    .option pop
"#
);

global_asm!(
    r#"
    .section .text.boot
    .global _start
_start:
    csrr a0, mhartid
    li t0, 2
    bgeu a0, t0, .Lboot_park
    bnez a0, .Lsecondary_wait

    .option push
    .option norelax
    la gp, __global_pointer$
    .option pop
    la sp, _stack_top
    mv a1, sp
    la t0, _bss_start
    la t1, _bss_end
1:
    bgeu t0, t1, 2f
    sb zero, 0(t0)
    addi t0, t0, 1
    j 1b
2:
    call kmain
    j .Lboot_park

.Lsecondary_wait:
    li t0, 0x02000004
    li t2, 8
    csrs mie, t2
3:
    lw t1, 0(t0)
    bnez t1, 4f
    wfi
    j 3b
4:
    sw zero, 0(t0)
    fence iorw, iorw
    j _start_secondary

    .global _start_secondary
    .balign 4
_start_secondary:
    .if {rp2350}
    csrci mstatus, 8
    csrw mie, zero
    fence.i
    .option push
    .option norelax
    la t0, RP2350_CORE1_RELEASE
    .option pop
    li t2, 100000
    li t3, 1
1:
    lw t1, 0(t0)
    beq t1, t3, 2f
    li t4, 3
    beq t1, t4, .Lboot_park
    addi t2, t2, -1
    bnez t2, 1b
    j .Lboot_park
2:
    fence r, rw
    .endif
    csrr a0, mhartid
    li t0, 1
    bne a0, t0, .Lboot_park
    .option push
    .option norelax
    la gp, __global_pointer$
    .option pop
    la sp, _stack_top
    li t0, 65536
    mul t1, a0, t0
    sub sp, sp, t1
    mv a1, sp
    call ksecondary_main

.Lboot_park:
    wfi
    j .Lboot_park
"#,
    rp2350 = const cfg!(feature = "platform-rp2350") as usize,
);
