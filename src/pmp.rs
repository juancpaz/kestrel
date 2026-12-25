//! Standard PMP isolates U-mode; unlocked entries do not restrict M-mode.

#[cfg(not(kani))]
use core::arch::asm;
#[cfg(not(kani))]
use core::ptr::addr_of;

use crate::task::MmioRegion;

const USER_RX: usize = 0x0d;
const USER_RW: usize = 0x0b;
const MMIO_RW_NAPOT: usize = 0x1b;
const DENY_NAPOT: usize = 0x18;
#[cfg(all(not(kani), target_arch = "riscv64"))]
const ALL_PHYSICAL_ADDRESSES: usize = (1usize << 54) - 1;
#[cfg(all(not(kani), target_arch = "riscv32"))]
const ALL_PHYSICAL_ADDRESSES: usize = usize::MAX;
const CONFIG_LO: usize = (USER_RW << 24) | (USER_RX << 8);
const CONFIG_HI: usize = DENY_NAPOT << 8;
pub const TASK_MEMORY_SIZE: usize = 12 * 1024;
pub const MAX_PMP_REGIONS: usize = 6;

const SNAPSHOT_TOR: u64 = 1;
const SNAPSHOT_NAPOT: u64 = 2;
const SNAPSHOT_READ: u64 = 1;
const SNAPSHOT_WRITE: u64 = 2;
const SNAPSHOT_EXECUTE: u64 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct PmpRegionSnapshot {
    pub index: u64,
    pub base_addr: u64,
    pub size_bytes: u64,
    pub mode: u64,
    pub permissions: u64,
}

#[cfg(not(kani))]
extern "C" {
    static _text_start: u8;
    static _kernel_end: u8;
    static _user_start: u8;
    static _user_code_end: u8;
    static _user_end: u8;
    static _user_tasks_end: u8;
}

#[cfg(not(kani))]
pub fn region_snapshot(
    slot: usize,
    mmio: Option<MmioRegion>,
    index: usize,
) -> Option<PmpRegionSnapshot> {
    let code_start = addr_of!(_user_start) as usize;
    let code_end = addr_of!(_user_code_end) as usize;
    let (base_addr, size_bytes, mode, permissions) = match index {
        1 => (
            code_start as u64,
            code_end.checked_sub(code_start)? as u64,
            SNAPSHOT_TOR,
            SNAPSHOT_READ | SNAPSHOT_EXECUTE,
        ),
        3 => {
            let (start, end) = task_range(slot);
            (
                start as u64,
                end.checked_sub(start)? as u64,
                SNAPSHOT_TOR,
                SNAPSHOT_READ | SNAPSHOT_WRITE,
            )
        }
        4 => {
            let region = mmio?;
            (
                region.start as u64,
                region.size as u64,
                SNAPSHOT_NAPOT,
                SNAPSHOT_READ | SNAPSHOT_WRITE,
            )
        }
        5 => (
            0,
            if usize::BITS == 64 {
                1u64 << 56
            } else {
                1u64 << 32
            },
            SNAPSHOT_NAPOT,
            0,
        ),
        _ => return None,
    };
    Some(PmpRegionSnapshot {
        index: index as u64,
        base_addr,
        size_bytes,
        mode,
        permissions,
    })
}

#[cfg(not(kani))]
pub fn task_range(slot: usize) -> (usize, usize) {
    assert!(slot < crate::task::MAX_TASKS);
    let start = addr_of!(_user_code_end) as usize + slot * TASK_MEMORY_SIZE;
    let end = start + TASK_MEMORY_SIZE;
    assert!(end <= addr_of!(_user_tasks_end) as usize);
    assert!(encode_tor(start, end).is_some());
    assert!(user_stack_range_valid(
        addr_of!(_text_start) as usize,
        addr_of!(_kernel_end) as usize,
        start,
        end
    ));
    (start, end)
}

fn mmio_range_valid(region: MmioRegion, kernel_start: usize) -> bool {
    region.size >= 8
        && region.size.is_power_of_two()
        && region.start.is_multiple_of(region.size)
        && region
            .start
            .checked_add(region.size)
            .is_some_and(|end| end <= kernel_start)
}

fn encode_napot(region: MmioRegion, kernel_start: usize) -> Option<usize> {
    if !mmio_range_valid(region, kernel_start) {
        return None;
    }
    Some((region.start >> 2) | ((region.size >> 3) - 1))
}

fn tor_range_valid(start: usize, end: usize) -> bool {
    start < end && start.is_multiple_of(4) && end.is_multiple_of(4)
}

fn encode_tor(start: usize, end: usize) -> Option<(usize, usize)> {
    tor_range_valid(start, end).then_some((start >> 2, end >> 2))
}

fn user_stack_range_valid(
    kernel_start: usize,
    kernel_end: usize,
    start: usize,
    end: usize,
) -> bool {
    kernel_start <= kernel_end
        && start >= kernel_end
        && start < end
        && start.is_multiple_of(4)
        && end.is_multiple_of(4)
}

#[cfg(kani)]
fn ranges_overlap(a_start: usize, a_end: usize, b_start: usize, b_end: usize) -> bool {
    a_start < b_end && b_start < a_end
}

#[cfg(kani)]
fn permission_is_wx_free(permission: usize) -> bool {
    permission & 0x06 != 0x06
}

#[cfg(not(kani))]
pub fn validate_mmio(region: MmioRegion) {
    assert_ne!(
        region,
        MmioRegion::GPIO,
        "GPIO MMIO is available only on platform-rp2350"
    );
    assert_ne!(
        region,
        MmioRegion::I2C,
        "I2C MMIO is available only on platform-rp2350"
    );
    assert!(
        encode_napot(region, addr_of!(_text_start) as usize).is_some(),
        "invalid MMIO range"
    );
}

#[cfg(not(kani))]
fn mmio_address(region: Option<MmioRegion>) -> usize {
    match region {
        Some(region) => {
            encode_napot(region, addr_of!(_text_start) as usize).expect("invalid MMIO range")
        }
        None => 0,
    }
}

#[cfg(not(kani))]
fn config_hi(region: Option<MmioRegion>) -> usize {
    CONFIG_HI | if region.is_some() { MMIO_RW_NAPOT } else { 0 }
}

#[cfg(not(kani))]
fn write_config(region: Option<MmioRegion>) {
    #[cfg(target_arch = "riscv64")]
    // SAFETY: The current kernel hart runs in M-mode and owns its hart-local
    // PMP CSRs; checked linker bounds and encodings constrain the entries.
    unsafe {
        asm!("csrw pmpcfg0, {}", in(reg) CONFIG_LO | (config_hi(region) << 32));
    }
    #[cfg(target_arch = "riscv32")]
    // SAFETY: RV32 exposes entries 0-7 through these M-mode PMP CSRs.
    unsafe {
        asm!("csrw pmpcfg0, {}", in(reg) CONFIG_LO);
        asm!("csrw pmpcfg1, {}", in(reg) config_hi(region));
    }
}

#[cfg(not(kani))]
fn read_config() -> (usize, usize) {
    let low: usize;
    // SAFETY: The current kernel hart reads its implemented M-mode PMP CSR.
    unsafe { asm!("csrr {}, pmpcfg0", out(reg) low) };
    #[cfg(target_arch = "riscv64")]
    {
        (low & 0xffff_ffff, low >> 32)
    }
    #[cfg(target_arch = "riscv32")]
    {
        let high: usize;
        // SAFETY: pmpcfg1 is available on RV32 and accessed in M-mode.
        unsafe { asm!("csrr {}, pmpcfg1", out(reg) high) };
        (low, high)
    }
}

#[cfg(not(kani))]
fn sync_pmp() {
    #[cfg(target_arch = "riscv64")]
    // SAFETY: The RV64 QEMU virt kernel runs in M-mode with the S extension;
    // no operands reference Rust memory.
    unsafe {
        asm!("sfence.vma zero, zero")
    };
}

#[cfg(not(kani))]
pub fn init() {
    let start = addr_of!(_user_start) as usize;
    let code_end = addr_of!(_user_code_end) as usize;
    let end = addr_of!(_user_end) as usize;
    let kernel_start = addr_of!(_text_start) as usize;
    let kernel_end = addr_of!(_kernel_end) as usize;
    assert!(start.is_multiple_of(32768));
    assert_eq!(code_end, start + 32768);
    assert_eq!(end, code_end + TASK_MEMORY_SIZE);
    let (code_start_addr, code_end_addr) =
        encode_tor(start, code_end).expect("invalid user code TOR range");
    let (task_start_addr, task_end_addr) =
        encode_tor(code_end, end).expect("invalid user task TOR range");
    assert!(user_stack_range_valid(
        kernel_start,
        kernel_end,
        code_end,
        end
    ));
    assert_eq!(
        addr_of!(_user_tasks_end) as usize,
        code_end + crate::task::MAX_TASKS * TASK_MEMORY_SIZE
    );

    // SAFETY: Linker bounds and encodings were checked above. M-mode owns the
    // PMP CSRs, and user mode is not running while the entries are initialized.
    unsafe {
        asm!("csrw pmpcfg0, zero");
        #[cfg(target_arch = "riscv32")]
        asm!("csrw pmpcfg1, zero");
        asm!("csrw pmpaddr0, {}", in(reg) code_start_addr);
        asm!("csrw pmpaddr1, {}", in(reg) code_end_addr);
        asm!("csrw pmpaddr2, {}", in(reg) task_start_addr);
        asm!("csrw pmpaddr3, {}", in(reg) task_end_addr);
        asm!("csrw pmpaddr4, zero");
        asm!("csrw pmpaddr5, {}", in(reg) ALL_PHYSICAL_ADDRESSES);
    }
    write_config(None);
    sync_pmp();
    // SAFETY: The current kernel hart executes fence.i after PMP initialization.
    unsafe { asm!("fence.i") };

    assert_configured(0, None);
}

#[cfg(not(kani))]
pub fn activate(slot: usize, region: Option<MmioRegion>) {
    let (start, end) = task_range(slot);
    let (task_start_addr, task_end_addr) =
        encode_tor(start, end).expect("invalid user task TOR range");
    let address = mmio_address(region);
    // SAFETY: The task bounds and optional MMIO encoding were validated above;
    // only M-mode accesses these CSRs and the old MMIO grant is disabled first.
    unsafe {
        let current = read_config();
        assert!(
            current == (CONFIG_LO, CONFIG_HI) || current == (CONFIG_LO, CONFIG_HI | MMIO_RW_NAPOT),
            "PMP is not initialized"
        );
        write_config(None);
        asm!("csrw pmpaddr2, {}", in(reg) task_start_addr);
        asm!("csrw pmpaddr3, {}", in(reg) task_end_addr);
        asm!("csrw pmpaddr4, {}", in(reg) address);
        write_config(region);
    }
    sync_pmp();
    assert_configured(slot, region);
}

#[cfg(not(kani))]
pub fn assert_configured(slot: usize, region: Option<MmioRegion>) {
    let start = addr_of!(_user_start) as usize;
    let code_end = addr_of!(_user_code_end) as usize;
    let (task_start, task_end) = task_range(slot);
    // SAFETY: Reading PMP CSRs in M-mode has no Rust memory operands.
    unsafe {
        let config = read_config();
        let actual_start: usize;
        let actual_code_end: usize;
        let actual_task_start: usize;
        let actual_task_end: usize;
        let actual_mmio: usize;
        let catch_all: usize;
        asm!("csrr {}, pmpaddr0", out(reg) actual_start);
        asm!("csrr {}, pmpaddr1", out(reg) actual_code_end);
        asm!("csrr {}, pmpaddr2", out(reg) actual_task_start);
        asm!("csrr {}, pmpaddr3", out(reg) actual_task_end);
        asm!("csrr {}, pmpaddr4", out(reg) actual_mmio);
        asm!("csrr {}, pmpaddr5", out(reg) catch_all);
        assert_eq!(
            config,
            (CONFIG_LO, config_hi(region)),
            "PMP configuration was not accepted"
        );
        assert_eq!(actual_start, start >> 2);
        assert_eq!(actual_code_end, code_end >> 2);
        assert_eq!(actual_task_start, task_start >> 2);
        assert_eq!(actual_task_end, task_end >> 2);
        assert_eq!(actual_mmio, mmio_address(region));
        assert_eq!(catch_all, ALL_PHYSICAL_ADDRESSES);
    }
}

#[cfg(kani)]
pub fn validate_mmio(_region: MmioRegion) {}

#[cfg(kani)]
pub fn init() {}

#[cfg(kani)]
pub fn activate(_slot: usize, _region: Option<MmioRegion>) {}

#[cfg(kani)]
pub fn assert_configured(_slot: usize, _region: Option<MmioRegion>) {}

#[cfg(kani)]
mod verification {
    use super::*;

    #[kani::proof]
    fn napot_encoding_rejects_invalid_or_overflowing_ranges() {
        let region = MmioRegion {
            start: kani::any(),
            size: kani::any(),
        };
        let kernel_start: usize = kani::any();
        let encoded = encode_napot(region, kernel_start);

        if let Some(address) = encoded {
            let end = region.start.checked_add(region.size);
            assert!(region.size >= 8);
            assert!(region.size.is_power_of_two());
            assert_eq!(region.start % region.size, 0);
            assert!(end.is_some());
            assert!(end.unwrap() <= kernel_start);
            assert_eq!(address, (region.start >> 2) | ((region.size >> 3) - 1));
        } else {
            assert!(
                region.size < 8
                    || !region.size.is_power_of_two()
                    || region.start % region.size.max(1) != 0
                    || region.start.checked_add(region.size).is_none()
                    || region.start.checked_add(region.size).unwrap() > kernel_start
            );
        }
    }

    #[kani::proof]
    fn tor_encoding_requires_ordered_four_byte_aligned_bounds() {
        let start: usize = kani::any();
        let end: usize = kani::any();

        if let Some((lower, upper)) = encode_tor(start, end) {
            assert!(start < end);
            assert_eq!(start % 4, 0);
            assert_eq!(end % 4, 0);
            assert_eq!(lower, start >> 2);
            assert_eq!(upper, end >> 2);
        } else {
            assert!(start >= end || start % 4 != 0 || end % 4 != 0);
        }
    }

    #[kani::proof]
    fn approved_user_regions_are_isolated_and_wx_free() {
        let kernel_start: usize = kani::any();
        let kernel_end: usize = kani::any();
        let stack_start: usize = kani::any();
        let stack_end: usize = kani::any();
        let mmio = MmioRegion {
            start: kani::any(),
            size: kani::any(),
        };

        kani::assume(kernel_start <= kernel_end);
        if user_stack_range_valid(kernel_start, kernel_end, stack_start, stack_end) {
            assert!(!ranges_overlap(
                kernel_start,
                kernel_end,
                stack_start,
                stack_end
            ));
        }
        if let Some(_encoded) = encode_napot(mmio, kernel_start) {
            let mmio_end = mmio.start.checked_add(mmio.size).unwrap();
            assert!(!ranges_overlap(
                kernel_start,
                kernel_end,
                mmio.start,
                mmio_end
            ));
        }

        assert!(permission_is_wx_free(USER_RX));
        assert!(permission_is_wx_free(USER_RW));
        assert!(permission_is_wx_free(MMIO_RW_NAPOT));
        assert!(permission_is_wx_free(DENY_NAPOT));
        assert_eq!(USER_RX & 0x06, 0x04);
        assert_eq!(USER_RW & 0x06, 0x02);
        assert_eq!(MMIO_RW_NAPOT & 0x06, 0x02);
    }
}
