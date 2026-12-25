pub const BEGIN: usize = 1;
pub const APPEND: usize = 2;
pub const EXECUTE: usize = 3;
pub const READ: usize = 4;
pub const LOG: usize = 5;
pub const LIST: usize = 1;
pub const CAT: usize = 2;
pub const WRITE: usize = 3;
pub const REMOVE: usize = 4;
pub const DMESG: usize = 5;
pub const LOG_BENCH: usize = 1;
pub const LOG_STRESS: usize = 2;
pub const LOG_I2C: usize = 3;
const FILES: usize = 8;
const FILE_BYTES: usize = 512;
const LOG_ENTRIES: usize = 64;
const LOG_ENTRY_BYTES: usize = 32;
const REQUEST_BYTES: usize = 528;
const OUTPUT_BYTES: usize = 2048;
const INVALID: usize = 1;
const NOT_FOUND: usize = 2;
const FULL: usize = 3;
const IO_ERROR: usize = 4;

trait StorageBackend {
    fn read(&self, offset: usize) -> Result<u8, ()>;
    fn write(&mut self, offset: usize, value: u8) -> Result<(), ()>;
}

#[repr(C)]
struct RamBackend {
    bytes: [u8; FILES * FILE_BYTES],
}

type ActiveBackend = RamBackend;

impl StorageBackend for RamBackend {
    #[link_section = ".user.text"]
    #[inline(never)]
    fn read(&self, offset: usize) -> Result<u8, ()> {
        if offset >= FILES * FILE_BYTES {
            return Err(());
        }
        Ok(self.bytes[offset])
    }

    #[link_section = ".user.text"]
    #[inline(never)]
    fn write(&mut self, offset: usize, value: u8) -> Result<(), ()> {
        if offset >= FILES * FILE_BYTES {
            return Err(());
        }
        self.bytes[offset] = value;
        Ok(())
    }
}

#[repr(C)]
struct File {
    name: [u8; 15],
    name_len: u8,
    len: u16,
    used: u8,
}

#[repr(C)]
struct State {
    result: usize,
    result_len: usize,
    backend: ActiveBackend,
    files: [File; FILES],
    logs: [[u8; LOG_ENTRY_BYTES]; LOG_ENTRIES],
    log_next: usize,
    log_count: usize,
    request: [u8; REQUEST_BYTES],
    request_len: usize,
    expected: usize,
    kind: usize,
    output: [u8; OUTPUT_BYTES],
    output_len: usize,
    output_pos: usize,
}

const _: () = assert!(core::mem::size_of::<State>() + 2048 <= crate::pmp::TASK_MEMORY_SIZE);

#[link_section = ".user.text"]
#[inline(never)]
fn log_byte(state: &mut State, byte: u8) {
    let slot = state.log_next;
    let len = state.logs[slot][0] as usize;
    if len < LOG_ENTRY_BYTES - 1 {
        state.logs[slot][len + 1] = byte;
        state.logs[slot][0] = (len + 1) as u8;
    }
}

#[link_section = ".user.text"]
#[inline(never)]
fn log_record(state: &mut State, kind: usize, name_len: usize) {
    state.logs[state.log_next][0] = 0;
    match kind {
        0 => {
            log_byte(state, b'b');
            log_byte(state, b'o');
            log_byte(state, b'o');
            log_byte(state, b't');
        }
        LOG_BENCH => {
            log_byte(state, b'b');
            log_byte(state, b'e');
            log_byte(state, b'n');
            log_byte(state, b'c');
            log_byte(state, b'h');
            log_byte(state, b' ');
            log_byte(state, b'i');
            log_byte(state, b'p');
            log_byte(state, b'c');
        }
        LOG_STRESS => {
            log_byte(state, b's');
            log_byte(state, b't');
            log_byte(state, b'r');
            log_byte(state, b'e');
            log_byte(state, b's');
            log_byte(state, b's');
            log_byte(state, b' ');
            log_byte(state, b's');
            log_byte(state, b'm');
            log_byte(state, b'p');
        }
        LOG_I2C => {
            log_byte(state, b'i');
            log_byte(state, b'2');
            log_byte(state, b'c');
            log_byte(state, b' ');
            log_byte(state, b's');
            log_byte(state, b'c');
            log_byte(state, b'a');
            log_byte(state, b'n');
        }
        _ => {
            log_byte(state, b'w');
            log_byte(state, b'r');
            log_byte(state, b'i');
            log_byte(state, b't');
            log_byte(state, b'e');
            log_byte(state, b' ');
            let mut i = 0;
            while i < name_len {
                log_byte(state, state.request[i]);
                i += 1;
            }
        }
    }
    log_byte(state, b'\r');
    log_byte(state, b'\n');
    state.log_next = (state.log_next + 1) % LOG_ENTRIES;
    if state.log_count < LOG_ENTRIES {
        state.log_count += 1;
    }
}

#[link_section = ".user.text"]
#[inline(never)]
fn output_byte(state: &mut State, byte: u8) -> bool {
    if state.output_len >= OUTPUT_BYTES {
        return false;
    }
    state.output[state.output_len] = byte;
    state.output_len += 1;
    true
}

#[link_section = ".user.text"]
#[inline(never)]
fn valid_name(state: &State, len: usize) -> bool {
    if len == 0 || len > 15 {
        return false;
    }
    let mut i = 0;
    while i < len {
        let c = state.request[i];
        if !(c >= b'a' && c <= b'z'
            || c >= b'A' && c <= b'Z'
            || c >= b'0' && c <= b'9'
            || c == b'_'
            || c == b'-'
            || c == b'.')
        {
            return false;
        }
        i += 1;
    }
    true
}

#[link_section = ".user.text"]
#[inline(never)]
fn find_file(state: &State, len: usize) -> usize {
    let mut slot = 0;
    while slot < FILES {
        let file = &state.files[slot];
        if file.used != 0 && file.name_len as usize == len {
            let mut i = 0;
            while i < len && file.name[i] == state.request[i] {
                i += 1;
            }
            if i == len {
                return slot;
            }
        }
        slot += 1;
    }
    FILES
}

#[link_section = ".user.text"]
#[inline(never)]
fn execute(state: &mut State) -> usize {
    state.output_len = 0;
    state.output_pos = 0;
    if state.kind == DMESG {
        if state.request_len != 0 {
            return INVALID;
        }
        let mut i = 0;
        while i < state.log_count {
            let slot = (state.log_next + LOG_ENTRIES - state.log_count + i) % LOG_ENTRIES;
            let len = state.logs[slot][0] as usize;
            let mut j = 0;
            while j < len {
                if !output_byte(state, state.logs[slot][j + 1]) {
                    return IO_ERROR;
                }
                j += 1;
            }
            i += 1;
        }
        return 0;
    }
    if state.kind == LIST {
        if state.request_len != 0 {
            return INVALID;
        }
        let mut slot = 0;
        while slot < FILES {
            if state.files[slot].used != 0 {
                let mut i = 0;
                while i < state.files[slot].name_len as usize {
                    if !output_byte(state, state.files[slot].name[i]) {
                        return IO_ERROR;
                    }
                    i += 1;
                }
                let mut len = state.files[slot].len as usize;
                if !output_byte(state, b' ') {
                    return IO_ERROR;
                }
                let mut hundreds = 0u8;
                while len >= 100 {
                    len -= 100;
                    hundreds += 1;
                }
                if hundreds != 0 && !output_byte(state, b'0' + hundreds) {
                    return IO_ERROR;
                }
                let mut tens = 0u8;
                while len >= 10 {
                    len -= 10;
                    tens += 1;
                }
                if (hundreds != 0 || tens != 0) && !output_byte(state, b'0' + tens) {
                    return IO_ERROR;
                }
                if !output_byte(state, b'0' + len as u8)
                    || !output_byte(state, b'\r')
                    || !output_byte(state, b'\n')
                {
                    return IO_ERROR;
                }
            }
            slot += 1;
        }
        return 0;
    }
    let mut name_len = 0;
    while name_len < state.request_len && state.request[name_len] != b' ' {
        name_len += 1;
    }
    if !valid_name(state, name_len) {
        return INVALID;
    }
    let slot = find_file(state, name_len);
    if state.kind == WRITE {
        if name_len >= state.request_len {
            return INVALID;
        }
        let content_len = state.request_len - name_len - 1;
        if content_len == 0 || content_len > FILE_BYTES {
            return INVALID;
        }
        let mut target = slot;
        if target == FILES {
            target = 0;
            while target < FILES && state.files[target].used != 0 {
                target += 1;
            }
            if target == FILES {
                return FULL;
            }
        }
        let mut i = 0;
        while i < content_len {
            if let Err(()) = state
                .backend
                .write(target * FILE_BYTES + i, state.request[name_len + 1 + i])
            {
                return IO_ERROR;
            }
            i += 1;
        }
        i = 0;
        while i < name_len {
            state.files[target].name[i] = state.request[i];
            i += 1;
        }
        state.files[target].name_len = name_len as u8;
        state.files[target].len = content_len as u16;
        state.files[target].used = 1;
        log_record(state, WRITE + LOG_I2C + 1, name_len);
        return 0;
    }
    if name_len != state.request_len {
        return INVALID;
    }
    if slot == FILES {
        return NOT_FOUND;
    }
    if state.kind == REMOVE {
        state.files[slot].used = 0;
        return 0;
    }
    if state.kind != CAT {
        return INVALID;
    }
    let mut i = 0;
    while i < state.files[slot].len as usize {
        let value = match state.backend.read(slot * FILE_BYTES + i) {
            Ok(value) => value,
            Err(()) => return IO_ERROR,
        };
        if !output_byte(state, value) {
            return IO_ERROR;
        }
        i += 1;
    }
    0
}

#[link_section = ".user.text"]
#[no_mangle]
extern "C" fn storage_dispatch(state: &mut State, op: usize, arg: usize, len: usize) -> usize {
    state.result = 0;
    state.result_len = 0;
    if op == BEGIN {
        if arg < LIST || arg > DMESG || len > REQUEST_BYTES {
            return INVALID;
        }
        state.kind = arg;
        state.expected = len;
        state.request_len = 0;
        return 0;
    }
    if op == APPEND {
        if state.kind == 0
            || len == 0
            || len > core::mem::size_of::<usize>()
            || len > state.expected - state.request_len
        {
            return INVALID;
        }
        let mut i = 0;
        while i < len {
            state.request[state.request_len] = (arg >> (i * 8)) as u8;
            state.request_len += 1;
            i += 1;
        }
        return 0;
    }
    if op == EXECUTE {
        if state.kind == 0 || state.request_len != state.expected {
            return INVALID;
        }
        let result = execute(state);
        state.kind = 0;
        return result;
    }
    if op == READ {
        let mut i = 0;
        while i < core::mem::size_of::<usize>() && state.output_pos < state.output_len {
            state.result |= (state.output[state.output_pos] as usize) << (i * 8);
            state.output_pos += 1;
            i += 1;
        }
        state.result_len = i;
        return 0;
    }
    if op == LOG {
        if arg < LOG_BENCH || arg > LOG_I2C {
            return INVALID;
        }
        log_record(state, arg, 0);
        return 0;
    }
    INVALID
}

#[link_section = ".user.text"]
#[no_mangle]
extern "C" fn storage_init(state: &mut State) {
    log_record(state, 0, 0);
}

xlen_global_asm!(
    r#"
    .section .user.text,"ax"
    .option push
    .option norelax
    .balign 4
    .global storage_server_task
storage_server_task:
    la s1, _user_storage_bss
    mv a0, s1
    call storage_init
.Lstorage_wait:
    li a0, 1
    li a7, {recv}
    ecall
    li t0, {peer_gone}
    beq a0, t0, .Lstorage_exit
    li t0, 1
    bne a0, t0, .Lstorage_fail
    mv a0, s1
    call storage_dispatch
    mv a1, a0
    REG_LOAD a2, 0, s1
    REG_LOAD a3, 1, s1
    li a4, 0
    li a5, 1000
    li a0, 1
    li a7, {send_timeout}
    ecall
    beqz a0, .Lstorage_wait
    li t0, {timed_out}
    beq a0, t0, .Lstorage_wait
    li t0, {peer_gone}
    beq a0, t0, .Lstorage_exit
.Lstorage_fail:
    li a0, 1
    j .Lstorage_exit_call
.Lstorage_exit:
    li a0, 0
.Lstorage_exit_call:
    li a7, {exit}
    ecall
    unimp
    .option pop
"#,
    recv = const crate::user::SYS_RECV,
    send_timeout = const crate::user::SYS_SEND_TIMEOUT,
    exit = const crate::user::SYS_EXIT,
    peer_gone = const crate::ipc::PEER_GONE,
    timed_out = const crate::ipc::TIMED_OUT,
);

extern "C" {
    pub fn storage_server_task();
    #[cfg(test)]
    pub fn storage_ring_test_client();
    #[cfg(test)]
    pub fn storage_unauthorized_test_client();
}

#[cfg(test)]
xlen_global_asm!(
    r#"
    .section .user.text,"ax"
    .option push
    .option norelax
    .balign 4
    .global storage_unauthorized_test_client
storage_unauthorized_test_client:
    li a0, 0
    li a1, 0
    li a5, 0
    li a7, {send_timeout}
    ecall
    li t0, {timed_out}
    bne a0, t0, .Lstorage_test_fail
    li a0, 0
    j .Lstorage_test_exit
    .global storage_ring_test_client
storage_ring_test_client:
    li s0, 0
.Lstorage_test_log:
    li a1, {log}
    andi a2, s0, 1
    addi a2, a2, 1
    li a3, 0
    jal ra, .Lstorage_test_rpc
    addi s0, s0, 1
    li t0, 70
    bltu s0, t0, .Lstorage_test_log
    li a1, {begin}
    li a2, {dmesg}
    li a3, 0
    jal ra, .Lstorage_test_rpc
    li a1, {execute}
    li a2, 0
    li a3, 0
    jal ra, .Lstorage_test_rpc
    li s0, 6
    li s2, 0
    la s1, .Lstorage_test_bench
.Lstorage_test_read:
    li a1, {read}
    li a2, 0
    li a3, 0
    jal ra, .Lstorage_test_rpc
    beqz a3, .Lstorage_test_fail
    mv s3, a2
    mv s4, a3
.Lstorage_test_byte:
    li t0, 70
    bgeu s0, t0, .Lstorage_test_fail
    andi t0, s3, 255
    add t1, s1, s2
    lbu t2, 0(t1)
    bne t0, t2, .Lstorage_test_fail
    srli s3, s3, 8
    addi s4, s4, -1
    addi s2, s2, 1
    add t1, s1, s2
    lbu t2, 0(t1)
    bnez t2, .Lstorage_test_next_byte
    addi s0, s0, 1
    li s2, 0
    li t0, 8
    beq s0, t0, .Lstorage_test_done
    andi t0, s0, 1
    beqz t0, .Lstorage_test_choose_bench
    la s1, .Lstorage_test_stress
    j .Lstorage_test_next_byte
.Lstorage_test_choose_bench:
    la s1, .Lstorage_test_bench
.Lstorage_test_next_byte:
    bnez s4, .Lstorage_test_byte
    j .Lstorage_test_read
.Lstorage_test_done:
    li t0, 8
    bne s0, t0, .Lstorage_test_fail
    bnez s2, .Lstorage_test_fail
    li a0, 0
    j .Lstorage_test_exit
.Lstorage_test_rpc:
    li a0, 6
    li a4, 0
    li a5, 1000
    li a7, {send_timeout}
    ecall
    bnez a0, .Lstorage_test_fail
    li a0, 6
    li a1, 1000
    li a7, {recv_timeout}
    ecall
    li t0, 6
    bne a0, t0, .Lstorage_test_fail
    bnez a1, .Lstorage_test_fail
    ret
.Lstorage_test_fail:
    li a0, 1
.Lstorage_test_exit:
    li a7, {exit}
    ecall
    unimp
.Lstorage_test_bench: .asciz "bench ipc\r\n"
.Lstorage_test_stress: .asciz "stress smp\r\n"
    .option pop
"#,
    begin = const BEGIN,
    execute = const EXECUTE,
    read = const READ,
    log = const LOG,
    dmesg = const DMESG,
    send_timeout = const crate::user::SYS_SEND_TIMEOUT,
    recv_timeout = const crate::user::SYS_RECV_TIMEOUT,
    exit = const crate::user::SYS_EXIT,
    timed_out = const crate::ipc::TIMED_OUT,
);

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;

    fn state() -> State {
        // SAFETY: State contains only integers and byte arrays, for which zero is valid.
        unsafe { MaybeUninit::<State>::zeroed().assume_init() }
    }

    #[test_case]
    fn storage_protocol_checks_bounds_and_preserves_full_file() {
        let mut state = state();
        assert_eq!(storage_dispatch(&mut state, APPEND, 0, 1), INVALID);
        assert_eq!(
            storage_dispatch(&mut state, BEGIN, WRITE, REQUEST_BYTES + 1),
            INVALID
        );
        assert_eq!(storage_dispatch(&mut state, BEGIN, WRITE, 514), 0);
        assert_eq!(storage_dispatch(&mut state, EXECUTE, 0, 0), INVALID);
        let mut i = 0;
        while i < 514 {
            let byte = if i == 0 {
                b'a'
            } else if i == 1 {
                b' '
            } else {
                b'x'
            };
            assert_eq!(storage_dispatch(&mut state, APPEND, byte as usize, 1), 0);
            i += 1;
        }
        assert_eq!(storage_dispatch(&mut state, APPEND, 0, 1), INVALID);
        assert_eq!(storage_dispatch(&mut state, EXECUTE, 0, 0), 0);
        assert_eq!(state.files[0].len, 512);
        assert_eq!(storage_dispatch(&mut state, BEGIN, LIST, 0), 0);
        assert_eq!(storage_dispatch(&mut state, EXECUTE, 0, 0), 0);
        assert_eq!(&state.output[..state.output_len], b"a 512\r\n");
        assert_eq!(storage_dispatch(&mut state, BEGIN, CAT, 1), 0);
        assert_eq!(storage_dispatch(&mut state, APPEND, b'a' as usize, 1), 0);
        assert_eq!(storage_dispatch(&mut state, EXECUTE, 0, 0), 0);
        assert_eq!(state.output_len, 512);
        assert!(state.output[..512].iter().all(|byte| *byte == b'x'));
    }

    #[test_case]
    fn log_ring_overwrites_oldest_entries_in_order() {
        let mut state = state();
        storage_init(&mut state);
        for i in 0..70 {
            log_record(
                &mut state,
                if i % 2 == 0 { LOG_BENCH } else { LOG_STRESS },
                0,
            );
        }
        assert_eq!(state.log_count, LOG_ENTRIES);
        assert_eq!(storage_dispatch(&mut state, BEGIN, DMESG, 0), 0);
        assert_eq!(storage_dispatch(&mut state, EXECUTE, 0, 0), 0);
        let mut pos = 0;
        for i in 6..70 {
            let expected: &[u8] = if i % 2 == 0 {
                b"bench ipc\r\n"
            } else {
                b"stress smp\r\n"
            };
            assert_eq!(&state.output[pos..pos + expected.len()], expected);
            pos += expected.len();
        }
        assert_eq!(state.output_len, pos);
    }
}
