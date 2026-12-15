#[cfg(target_arch = "riscv64")]
macro_rules! xlen_global_asm {
    ($body:literal $(, $name:ident = const $value:expr)* $(,)?) => {
        core::arch::global_asm!(
            concat!(
                ".macro REG_STORE reg, slot, base=sp\n",
                "sd \\reg, (\\slot * 8)(\\base)\n.endm\n",
                ".macro REG_LOAD reg, slot, base=sp\n",
                "ld \\reg, (\\slot * 8)(\\base)\n.endm\n",
                $body,
                "\n.purgem REG_STORE\n.purgem REG_LOAD\n"
            ),
            $($name = const $value),*
        );
    };
}

#[cfg(target_arch = "riscv32")]
macro_rules! xlen_global_asm {
    ($body:literal $(, $name:ident = const $value:expr)* $(,)?) => {
        core::arch::global_asm!(
            concat!(
                ".macro REG_STORE reg, slot, base=sp\n",
                "sw \\reg, (\\slot * 4)(\\base)\n.endm\n",
                ".macro REG_LOAD reg, slot, base=sp\n",
                "lw \\reg, (\\slot * 4)(\\base)\n.endm\n",
                $body,
                "\n.purgem REG_STORE\n.purgem REG_LOAD\n"
            ),
            $($name = const $value),*
        );
    };
}
