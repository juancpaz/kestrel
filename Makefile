.PHONY: build run debug test check-rv32 build-rp2350 check-rp2350 lint kani verify audit

TARGET := target/riscv64gc-unknown-none-elf/debug/kestrel
QEMU := qemu-system-riscv64
QEMU_FLAGS := -accel tcg,thread=multi -machine virt -smp 2 -bios none -nographic -kernel $(TARGET)

build:
	cargo build

run: build
	$(QEMU) $(QEMU_FLAGS)

debug: build
	$(QEMU) $(QEMU_FLAGS) -S -s

test: build
	CARGO_TARGET_RISCV64GC_UNKNOWN_NONE_ELF_RUNNER="timeout 3s $(QEMU) -accel tcg,thread=multi -machine virt -smp 2 -bios none -nographic -kernel" cargo test </dev/null
	python3 scripts/test_shell.py

check-rv32:
	cargo build --target riscv32imac-unknown-none-elf

build-rp2350:
	cargo build --target riscv32imac-unknown-none-elf --no-default-features --features platform-rp2350
	python3 scripts/elf2uf2.py target/riscv32imac-unknown-none-elf/debug/kestrel target/kestrel-rp2350.uf2

check-rp2350: build-rp2350

lint:
	cargo clippy --all-targets --target riscv64gc-unknown-none-elf -- -D warnings
	cargo clippy --all-targets --target riscv32imac-unknown-none-elf -- -D warnings
	cargo clippy --bin kestrel --target riscv32imac-unknown-none-elf --no-default-features --features platform-rp2350 -- -D warnings

verify:
	@cargo kani --version >/dev/null 2>&1 || { printf '%s\n' 'cargo-kani is not installed; install Kani before running make kani or make verify.'; exit 1; }
	cargo kani

kani: verify

audit:
	python3 scripts/audit.py
