OUTPUT_ARCH(riscv)
ENTRY(_start)

SECTIONS
{
    . = 0x80000000;

    . = ALIGN(4096);
    _text_start = .;
    .text.boot : {
        KEEP(*(.text.boot))
    }

    .text : {
        *(.text .text.*)
    }
    . = ALIGN(4096);
    _text_end = .;

    _rodata_start = .;
    .rodata : {
        *(.rodata .rodata.*)
        *(.srodata .srodata.*)
    }
    . = ALIGN(4096);
    _rodata_end = .;

    _data_start = .;
    .data : {
        PROVIDE(__global_pointer$ = . + 0x800);
        *(.data .data.*)
        *(.sdata .sdata.*)
    }
    . = ALIGN(4096);
    _data_end = .;

    .bss (NOLOAD) : {
        _bss_start = .;
        *(.sbss .sbss.*)
        *(.bss .bss.*)
        *(COMMON)
        . = ALIGN(4096);
        _bss_end = .;
    }

    .stack (NOLOAD) : {
        _stack_bottom = .;
        . += 128K;
        _stack_top = .;
    }
    . = ALIGN(4096);
    _kernel_end = .;

    . = ALIGN(16384);
    _user_start = .;
    .user.text : {
        KEEP(*(.user.text))
        . = ALIGN(16384);
    }
    _user_code_end = .;
    ASSERT(_user_code_end - _user_start == 16384, "user code exceeds four pages")

    .user.data (NOLOAD) : {
        _user_data_start = .;
        . += 12K;
        _user_end = .;
        _user_shell_bss = .;
        . += 1K;
        . += 59K;
    }
    _user_tasks_end = .;
}
