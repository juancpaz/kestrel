.PHONY: build run debug test check-rv32 lint verify audit

TARGET := target/riscv64gc-unknown-none-elf/debug/kestrel
QEMU := qemu-system-riscv64
QEMU_FLAGS := -machine virt -bios none -nographic -kernel $(TARGET)

build:
	cargo build

run: build
	$(QEMU) $(QEMU_FLAGS)

debug: build
	$(QEMU) $(QEMU_FLAGS) -S -s

test: build
	CARGO_TARGET_RISCV64GC_UNKNOWN_NONE_ELF_RUNNER="timeout 3s $(QEMU) -machine virt -bios none -nographic -kernel" cargo test </dev/null
	python3 scripts/test_shell.py

check-rv32:
	cargo build --target riscv32imac-unknown-none-elf

lint:
	cargo clippy --all-targets --target riscv64gc-unknown-none-elf -- -D warnings
	cargo clippy --all-targets --target riscv32imac-unknown-none-elf -- -D warnings

verify:
	@cargo kani --version >/dev/null 2>&1 || { printf '%s\n' 'cargo-kani is not installed; install Kani before running make verify.'; exit 1; }
	cargo kani

audit:
	python3 scripts/audit.py
