use core::arch::global_asm;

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
