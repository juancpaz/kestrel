fn main() {
    let rp2350 = std::env::var_os("CARGO_FEATURE_PLATFORM_RP2350").is_some();
    let qemu = std::env::var_os("CARGO_FEATURE_PLATFORM_QEMU").is_some();
    assert_ne!(rp2350, qemu, "select exactly one platform feature");
    let target = std::env::var("TARGET").expect("Cargo provides TARGET");
    assert!(
        !rp2350 || target == "riscv32imac-unknown-none-elf",
        "RP2350 requires riscv32imac-unknown-none-elf"
    );
    if target.starts_with("riscv") {
        let script = if rp2350 {
            "linker-rp2350.ld"
        } else {
            "src/linker.ld"
        };
        println!("cargo:rustc-link-arg=-T{script}");
        println!("cargo:rerun-if-changed={script}");
    }
}
