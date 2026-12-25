OUTPUT_ARCH(riscv)
ENTRY(_flash_start)

MEMORY {
    FLASH (rx) : ORIGIN = 0x10000000, LENGTH = 4M
    RAM (rwx) : ORIGIN = 0x20000000, LENGTH = 520K
}

SECTIONS {
    .start_block : { KEEP(*(.start_block)) } > FLASH
    .flash.text : { KEEP(*(.flash.text)) } > FLASH
    .ram_image : {
        _text_start = .;
        KEEP(*(.text.boot))
        *(.text .text.*)
        . = ALIGN(4096);
        _text_end = .;
        _rodata_start = .;
        *(.rodata .rodata.* .srodata .srodata.*)
        . = ALIGN(4096);
        _rodata_end = .;
        _data_start = .;
        PROVIDE(__global_pointer$ = . + 0x800);
        *(.data .data.* .sdata .sdata.*)
        . = ALIGN(4096);
        _data_end = .;
        . = ALIGN(32768);
        _user_start = .;
        KEEP(*(.user.text))
        . = ALIGN(32768);
        _user_code_end = .;
    } > RAM AT> FLASH
    ASSERT(_user_code_end - _user_start == 32768, "user code exceeds eight pages")
    _ram_image_load = LOADADDR(.ram_image);
    _ram_image_start = ADDR(.ram_image);
    _ram_image_end = ADDR(.ram_image) + SIZEOF(.ram_image);
    .bss (NOLOAD) : {
        _bss_start = .;
        *(.sbss .sbss.* .bss .bss.*)
        *(COMMON)
        . = ALIGN(4096);
        _bss_end = .;
    } > RAM
    .stack (NOLOAD) : {
        _stack_bottom = .;
        . += 128K;
        _stack_top = .;
    } > RAM
    .user.data ALIGN(16384) (NOLOAD) : {
        _kernel_end = .;
        _user_data_start = .;
        . += 16K;
        _user_end = .;
        _user_shell_bss = .;
        . += 1K;
        . += 79K;
        _user_storage_bss = .;
        . += 16K;
        _user_tasks_end = .;
    } > RAM
}
