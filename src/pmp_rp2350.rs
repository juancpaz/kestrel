//! Hazard3 PMP: all user permissions precede the explicit catch-all deny.

use core::arch::asm;
use core::ptr::addr_of;

use crate::task::{MmioRegion, MAX_TASKS};

pub const TASK_MEMORY_SIZE: usize = 16 * 1024;
const USER_CODE_SIZE: usize = 32 * 1024;
pub const MAX_PMP_REGIONS: usize = 4;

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
const RX: usize = 0x1d;
// RP2350-E6: read and execute bits are transposed relative to standard RISC-V.
const RW: usize = 0x1e;
const DENY: usize = 0x18;
const ALL: usize = 0x3fff_ffff;
const NAPOT_GRAIN_BITS: usize = 0b11;

extern "C" {
    static _user_start: u8;
    static _user_code_end: u8;
    static _user_data_start: u8;
    static _user_tasks_end: u8;
}

fn encode(start: usize, size: usize) -> usize {
    assert!(size >= 32 && size.is_power_of_two());
    assert_eq!(start % size, 0);
    assert!(start.checked_add(size).is_some());
    (start >> 2) | ((size >> 3) - 1)
}

pub fn task_range(slot: usize) -> (usize, usize) {
    assert!(slot < MAX_TASKS);
    let start = addr_of!(_user_data_start) as usize + slot * TASK_MEMORY_SIZE;
    let end = start + TASK_MEMORY_SIZE;
    assert!(end <= addr_of!(_user_tasks_end) as usize);
    assert_eq!(start % TASK_MEMORY_SIZE, 0);
    (start, end)
}

pub fn region_snapshot(
    slot: usize,
    mmio: Option<MmioRegion>,
    index: usize,
) -> Option<PmpRegionSnapshot> {
    let code_start = addr_of!(_user_start) as usize;
    let code_end = addr_of!(_user_code_end) as usize;
    let (base_addr, size_bytes, permissions) = match index {
        0 => (
            code_start as u64,
            code_end.checked_sub(code_start)? as u64,
            SNAPSHOT_READ | SNAPSHOT_EXECUTE,
        ),
        1 => {
            let (start, end) = task_range(slot);
            (
                start as u64,
                end.checked_sub(start)? as u64,
                SNAPSHOT_READ | SNAPSHOT_WRITE,
            )
        }
        2 => {
            let region = mmio?;
            (
                region.start as u64,
                region.size as u64,
                SNAPSHOT_READ | SNAPSHOT_WRITE,
            )
        }
        3 => (0, 1u64 << 32, 0),
        _ => return None,
    };
    Some(PmpRegionSnapshot {
        index: index as u64,
        base_addr,
        size_bytes,
        mode: SNAPSHOT_NAPOT,
        permissions,
    })
}

pub fn validate_mmio(region: MmioRegion) {
    assert!(
        region == MmioRegion::UART || region == MmioRegion::GPIO || region == MmioRegion::I2C,
        "unsupported MMIO region"
    );
    encode(region.start, region.size);
}

pub fn init() {
    let code = addr_of!(_user_start) as usize;
    assert_eq!(addr_of!(_user_code_end) as usize - code, USER_CODE_SIZE);
    let code_address = encode(code, USER_CODE_SIZE);
    // SAFETY: Hart 0 is in M-mode, U-mode is stopped, and the linker and
    // checked NAPOT encoding establish the shared code and catch-all bounds.
    unsafe {
        asm!("csrw pmpcfg0, zero");
        asm!("csrw pmpcfg1, zero");
        asm!("csrw pmpaddr0, {}", in(reg) code_address);
        asm!("csrw pmpaddr3, {}", in(reg) ALL);
    }
    activate(0, None);
}

pub fn activate(slot: usize, region: Option<MmioRegion>) {
    let (start, _) = task_range(slot);
    let task = encode(start, TASK_MEMORY_SIZE);
    let mmio = region.map(|region| {
        validate_mmio(region);
        encode(region.start, region.size)
    });
    let config = RX | (RW << 8) | (if mmio.is_some() { RW << 16 } else { 0 }) | (DENY << 24);
    // SAFETY: The checked aligned NAPOT ranges are kernel-owned configuration;
    // user execution is stopped while the old permissions are replaced.
    unsafe {
        asm!("csrw pmpcfg0, zero");
        asm!("csrw pmpaddr1, {}", in(reg) task);
        asm!("csrw pmpaddr2, {}", in(reg) mmio.unwrap_or(0));
        asm!("csrw pmpcfg0, {}", in(reg) config);
        asm!("fence.i");
    }
    assert_configured(slot, region);
}

pub fn assert_configured(slot: usize, region: Option<MmioRegion>) {
    let (start, _) = task_range(slot);
    let expected = RX | (RW << 8) | (if region.is_some() { RW << 16 } else { 0 }) | (DENY << 24);
    let config: usize;
    let code: usize;
    let task: usize;
    let deny: usize;
    // SAFETY: These readable PMP CSRs belong to the current M-mode hart.
    unsafe {
        asm!("csrr {}, pmpcfg0", out(reg) config);
        asm!("csrr {}, pmpaddr0", out(reg) code);
        asm!("csrr {}, pmpaddr1", out(reg) task);
        asm!("csrr {}, pmpaddr3", out(reg) deny);
    }
    assert_eq!(config, expected);
    // The RP2350-era Hazard3 CSR read path clears these internally fixed-one
    // NAPOT bits. Keep the written encoding and all significant readback bits.
    assert_eq!(
        code | NAPOT_GRAIN_BITS,
        encode(addr_of!(_user_start) as usize, USER_CODE_SIZE)
    );
    assert_eq!(task | NAPOT_GRAIN_BITS, encode(start, TASK_MEMORY_SIZE));
    assert_eq!(deny | NAPOT_GRAIN_BITS, ALL);
    if let Some(region) = region {
        let actual: usize;
        // SAFETY: The current M-mode hart may read its PMP address register.
        unsafe { asm!("csrr {}, pmpaddr2", out(reg) actual) };
        assert_eq!(actual | NAPOT_GRAIN_BITS, encode(region.start, region.size));
    }
}
