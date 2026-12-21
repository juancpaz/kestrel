use crate::platform::PlatformHal;
use core::arch::asm;

xlen_global_asm!(
    r#"
    .section .text
    .balign 4
    .global trap_vector
trap_vector:
    # mscratch holds a trusted kernel stack only while U-mode is running.
    csrrw sp, mscratch, sp
    bnez sp, .Luser_trap
    csrrw sp, mscratch, sp
    addi sp, sp, -{trap_frame}
    REG_STORE t0, 5, sp
    addi t0, sp, {trap_frame}
    REG_STORE t0, 2, sp
    j .Lsave_registers
.Luser_trap:
    addi sp, sp, -{trap_frame}
    REG_STORE t0, 5, sp
    csrr t0, mscratch
    REG_STORE t0, 2, sp
    csrw mscratch, zero
.Lsave_registers:
    REG_STORE zero, 0, sp
    REG_STORE ra, 1, sp
    REG_STORE gp, 3, sp
    REG_STORE tp, 4, sp
    REG_STORE t1, 6, sp
    REG_STORE t2, 7, sp
    REG_STORE s0, 8, sp
    REG_STORE s1, 9, sp
    REG_STORE a0, 10, sp
    REG_STORE a1, 11, sp
    REG_STORE a2, 12, sp
    REG_STORE a3, 13, sp
    REG_STORE a4, 14, sp
    REG_STORE a5, 15, sp
    REG_STORE a6, 16, sp
    REG_STORE a7, 17, sp
    REG_STORE s2, 18, sp
    REG_STORE s3, 19, sp
    REG_STORE s4, 20, sp
    REG_STORE s5, 21, sp
    REG_STORE s6, 22, sp
    REG_STORE s7, 23, sp
    REG_STORE s8, 24, sp
    REG_STORE s9, 25, sp
    REG_STORE s10, 26, sp
    REG_STORE s11, 27, sp
    REG_STORE t3, 28, sp
    REG_STORE t4, 29, sp
    REG_STORE t5, 30, sp
    REG_STORE t6, 31, sp
    .option push
    .option norelax
    la gp, __global_pointer$
    .option pop
    csrr t0, mstatus
    li t1, 0x1800
    and t0, t0, t1
    bnez t0, .Lhandler_ready
    REG_LOAD tp, 34, sp
.Lhandler_ready:
    mv a0, sp
    call trap_handler

    csrr t0, mstatus
    li t1, 0x1800
    and t0, t0, t1
    bnez t0, .Lrestore_registers
    addi t0, sp, {trap_frame}
    csrw mscratch, t0
.Lrestore_registers:
    REG_LOAD ra, 1, sp
    REG_LOAD gp, 3, sp
    REG_LOAD tp, 4, sp
    REG_LOAD t0, 5, sp
    REG_LOAD t1, 6, sp
    REG_LOAD t2, 7, sp
    REG_LOAD s0, 8, sp
    REG_LOAD s1, 9, sp
    REG_LOAD a0, 10, sp
    REG_LOAD a1, 11, sp
    REG_LOAD a2, 12, sp
    REG_LOAD a3, 13, sp
    REG_LOAD a4, 14, sp
    REG_LOAD a5, 15, sp
    REG_LOAD a6, 16, sp
    REG_LOAD a7, 17, sp
    REG_LOAD s2, 18, sp
    REG_LOAD s3, 19, sp
    REG_LOAD s4, 20, sp
    REG_LOAD s5, 21, sp
    REG_LOAD s6, 22, sp
    REG_LOAD s7, 23, sp
    REG_LOAD s8, 24, sp
    REG_LOAD s9, 25, sp
    REG_LOAD s10, 26, sp
    REG_LOAD s11, 27, sp
    REG_LOAD t3, 28, sp
    REG_LOAD t4, 29, sp
    REG_LOAD t5, 30, sp
    REG_LOAD t6, 31, sp
    REG_LOAD sp, 2, sp
    mret
"#,
    trap_frame = const 32 * core::mem::size_of::<usize>(),
);

extern "C" {
    fn trap_vector();
    fn user_resume();
}

pub fn init() {
    init_hart(crate::cpu::hart_id());
}

pub fn init_hart(hart: usize) {
    assert_ne!(crate::cpu::exception_stack_top(hart), 0);
    // SAFETY: The current hart runs in M-mode; the aligned trap_vector is linked into
    // executable kernel text, and interrupts are disabled on this hart before
    // installing the shared trap vector and initializing its mscratch state.
    unsafe {
        asm!("csrci mstatus, 8");
        asm!("csrw mscratch, zero");
        asm!("csrw mtvec, {}", in(reg) trap_vector as *const ());
    }
}

pub fn assert_ready() {
    let vector: usize;
    let scratch: usize;
    // SAFETY: mtvec and mscratch are M-mode CSRs owned by the current hart.
    unsafe {
        asm!("csrr {}, mtvec", out(reg) vector);
        asm!("csrr {}, mscratch", out(reg) scratch);
    }
    assert_eq!(vector, trap_vector as *const () as usize);
    assert_eq!(scratch, 0);
}

#[repr(C)]
pub(crate) struct TrapFrame {
    pub registers: [usize; 32],
}

pub(crate) fn finish_user_task(frame: &mut TrapFrame, result: usize, detail: usize) {
    frame.registers[2] = frame as *mut TrapFrame as usize + core::mem::size_of::<TrapFrame>();
    frame.registers[10] = result;
    frame.registers[11] = detail;
    // SAFETY: frame is the trusted trap frame, and user_resume is linked kernel
    // text expecting the saved kernel stack immediately above that frame.
    unsafe {
        let mut status: usize;
        asm!("csrr {}, mstatus", out(reg) status);
        status = (status & !((3 << 11) | (1 << 7))) | (3 << 11);
        asm!("csrw mstatus, {}", in(reg) status);
        asm!("csrw mepc, {}", in(reg) user_resume as *const ());
    }
}

fn terminate_user_task(frame: &mut TrapFrame, mepc: usize, cause: usize, detail: usize) {
    if crate::scheduler::active() {
        crate::scheduler::reschedule(
            frame,
            mepc,
            Some(crate::task::TaskResult { cause, detail }),
            crate::scheduler::SwitchReason::Exit,
        );
    } else {
        finish_user_task(frame, cause, detail);
    }
}

#[no_mangle]
extern "C" fn trap_handler(frame: &mut TrapFrame) {
    let mcause: usize;
    let mepc: usize;
    let status: usize;
    // SAFETY: The trap handler runs in M-mode and reads its trap CSRs.
    unsafe {
        asm!("csrr {}, mcause", out(reg) mcause);
        asm!("csrr {}, mepc", out(reg) mepc);
        asm!("csrr {}, mstatus", out(reg) status);
    }
    let from_user = status & (3 << 11) == 0;
    let hart = crate::cpu::hart_id();

    const INTERRUPT: usize = 1 << (usize::BITS - 1);
    const MACHINE_SOFTWARE: usize = 3;
    const MACHINE_TIMER: usize = 7;
    const MACHINE_EXTERNAL: usize = 11;
    if mcause == INTERRUPT | MACHINE_SOFTWARE {
        crate::platform::Platform::clear_ipi(hart);
        if from_user && crate::scheduler::active() {
            crate::scheduler::handle_software(hart, frame, mepc);
        }
        return;
    }
    if mcause == INTERRUPT | MACHINE_TIMER {
        crate::timer::handle_interrupt();
        if from_user && crate::scheduler::active() {
            crate::scheduler::handle_timer(hart, frame, mepc);
        } else if crate::scheduler::active() {
            crate::scheduler::handle_idle_timer(hart);
        }
        return;
    }
    if mcause == INTERRUPT | MACHINE_EXTERNAL {
        assert!(crate::scheduler::active(), "unexpected external interrupt");
        if from_user {
            crate::scheduler::handle_external(hart, frame, mepc);
        } else {
            crate::scheduler::handle_idle_external(hart);
        }
        return;
    }

    let mtval: usize;
    // SAFETY: mtval is an M-mode trap CSR.
    unsafe { asm!("csrr {}, mtval", out(reg) mtval) };
    if from_user && mcause == 8 {
        // SAFETY: The trapped U-mode ecall is four bytes; advancing mepc skips it.
        unsafe { asm!("csrw mepc, {}", in(reg) mepc + 4) };
        match frame.registers[17] {
            crate::user::SYS_EXIT => {
                terminate_user_task(frame, mepc + 4, 0, frame.registers[10]);
            }
            crate::user::SYS_YIELD => {
                if crate::scheduler::active() {
                    crate::scheduler::reschedule(
                        frame,
                        mepc + 4,
                        None,
                        crate::scheduler::SwitchReason::Yield,
                    );
                }
            }
            crate::user::SYS_SEND | crate::user::SYS_RECV | crate::user::SYS_RECV_OR_NOTIFY => {
                if crate::scheduler::active() {
                    let send = frame.registers[17] == crate::user::SYS_SEND;
                    let notify = frame.registers[17] == crate::user::SYS_RECV_OR_NOTIFY;
                    crate::scheduler::handle_ipc(frame, mepc + 4, send, notify);
                } else {
                    frame.registers[10] = crate::ipc::UNAVAILABLE;
                }
            }
            crate::user::SYS_WAIT_NOTIFY | crate::user::SYS_ACK_IRQ => {
                if crate::scheduler::active() {
                    if frame.registers[17] == crate::user::SYS_WAIT_NOTIFY {
                        crate::scheduler::wait_notify(frame, mepc + 4);
                    } else {
                        crate::scheduler::ack_irq(frame);
                    }
                } else {
                    frame.registers[10] = crate::ipc::UNAVAILABLE;
                }
            }
            crate::user::SYS_GET_TICKS => {
                let ticks = crate::timer::time();
                frame.registers[10] = ticks as usize;
                #[cfg(target_arch = "riscv32")]
                {
                    frame.registers[11] = (ticks >> 32) as usize;
                }
            }
            crate::user::SYS_SLEEP_MS => {
                if crate::scheduler::active() {
                    crate::scheduler::sleep_ms(frame, mepc + 4);
                } else {
                    frame.registers[10] = crate::ipc::UNAVAILABLE;
                }
            }
            crate::user::SYS_TASK_INFO => {
                if !crate::scheduler::active() {
                    frame.registers[10] = crate::ipc::UNAVAILABLE;
                } else if !crate::scheduler::task_info(frame) {
                    let address = frame.registers[11];
                    terminate_user_task(frame, mepc + 4, 7, address);
                }
            }
            crate::user::SYS_CAP_GRANT => {
                if crate::scheduler::active() {
                    crate::scheduler::grant_capability(frame, mepc + 4);
                } else {
                    frame.registers[10] = crate::ipc::UNAVAILABLE;
                }
            }
            crate::user::SYS_SYSINFO => crate::scheduler::sysinfo(frame),
            crate::user::SYS_CAP_INFO => crate::scheduler::cap_info(frame),
            crate::user::SYS_PMP_INFO => crate::scheduler::pmp_info(frame),
            crate::user::SYS_BOOTSEL => crate::scheduler::bootsel(frame),
            crate::user::SYS_RECV_TIMEOUT => {
                if crate::scheduler::active() {
                    crate::scheduler::receive_timeout(frame, mepc + 4);
                } else {
                    frame.registers[10] = crate::ipc::UNAVAILABLE;
                }
            }
            crate::user::SYS_SEND_TIMEOUT => {
                if crate::scheduler::active() {
                    crate::scheduler::send_timeout(frame, mepc + 4);
                } else {
                    frame.registers[10] = crate::ipc::UNAVAILABLE;
                }
            }
            syscall => {
                crate::println!("User error: unknown syscall {}", syscall);
                terminate_user_task(frame, mepc + 4, usize::MAX, syscall);
            }
        }
    } else if from_user && matches!(mcause, 1 | 5 | 7) {
        #[cfg(not(feature = "platform-rp2350"))]
        crate::println!(
            "Security violation: user access fault {}, address {:#x}, mepc={:#x}, hart={}",
            mcause,
            mtval,
            mepc,
            hart
        );
        #[cfg(feature = "platform-rp2350")]
        crate::println!(
            "Security violation: user access fault {}, mepc={:#x}; fault address unavailable",
            mcause,
            mepc
        );
        terminate_user_task(frame, mepc, mcause, mtval);
    } else if from_user {
        crate::println!(
            "User exception: mcause={:#x}, mepc={:#x}, mtval={:#x}",
            mcause,
            mepc,
            mtval
        );
        terminate_user_task(frame, mepc, usize::MAX, mcause);
    } else {
        panic!(
            "Unhandled trap: mcause={:#x}, mepc={:#x}, mtval={:#x}",
            mcause, mepc, mtval
        );
    }
}
