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
    bnez a0, 3f

    .option push
    .option norelax
    la gp, __global_pointer$
    .option pop
    la sp, _stack_top
    la t0, _bss_start
    la t1, _bss_end
1:
    bgeu t0, t1, 2f
    sb zero, 0(t0)
    addi t0, t0, 1
    j 1b
2:
    call kmain
3:
    wfi
    j 3b
"#
);
