#!/usr/bin/env python3
"""Exercise the real interactive shell over QEMU's UART."""

import os
from pathlib import Path
import re
import selectors
import signal
import subprocess
import sys
import time


ROOT = Path(__file__).resolve().parent.parent
PROMPT = b"kestrel> "


def main():
    command = [
        "timeout", "3s", "qemu-system-riscv64", "-machine", "virt", "-smp", "2",
        "-bios", "none",
        "-nographic", "-kernel", "target/riscv64gc-unknown-none-elf/debug/kestrel",
    ]
    process = subprocess.Popen(
        command, cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT, start_new_session=True,
    )
    selector = selectors.DefaultSelector()
    selector.register(process.stdout, selectors.EVENT_READ)
    buffered = b""
    transcript = bytearray()

    def wait_prompt():
        nonlocal buffered
        deadline = time.monotonic() + 2.8
        while PROMPT not in buffered:
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not selector.select(remaining):
                raise RuntimeError("shell prompt timed out")
            data = os.read(process.stdout.fileno(), 4096)
            if not data:
                raise RuntimeError("QEMU exited before the next shell prompt")
            buffered += data
            transcript.extend(data)
        result, buffered = buffered.split(PROMPT, 1)
        return result

    def command_output(command_bytes):
        process.stdin.write(command_bytes)
        process.stdin.flush()
        return wait_prompt()

    try:
        boot_output = wait_prompt()
        if (b"SMP hart 0 running task" not in boot_output
                or b"SMP hart 1 running task" not in boot_output):
            raise RuntimeError("both harts did not start scheduling user tasks")
        output = command_output(b"help\n")
        help_text = (
            b"help ps ticks sleep <ms> fault [mem|cap|spin]"
        )
        if (help_text not in output
                or b"grant <slot> <target_task_id> <rights>" not in output
                or b"led on|off|toggle|status|blink <ms>|blink off" not in output):
            raise RuntimeError("help output is incomplete")
        output = command_output(b"sysinfo\n")
        if (b"ARCH        RV64" not in output
                or b"PLATFORM    QEMU" not in output
                or b"PMP         TOR" not in output
                or not re.search(rb"TIMER_HZ    0000000000989680", output)
                or b"Harts: 2/2 active" not in output):
            raise RuntimeError("sysinfo did not report the QEMU system configuration")
        output = command_output(b"caps\n")
        if (b"Endpoint" not in output or b"Fault" not in output
                or b"SYSINFO|REBOOT" not in output or b"SEND|RECV" not in output):
            raise RuntimeError("caps did not list the shell's occupied capabilities and rights")
        if b"SEND|RECV|GRANT" not in output:
            raise RuntimeError("caps did not show the delegable GPIO capability")
        output = command_output(b"pmp\n")
        if (not re.search(rb"1 .* TOR R-X", output)
                or not re.search(rb"3 .* TOR RW-", output)
                or not re.search(rb"5 .* NAPOT ---", output)):
            raise RuntimeError("pmp did not list the shell's active protection regions")
        output = command_output(b"bootsel\n")
        if b"BOOTSEL unsupported on this platform" not in output:
            raise RuntimeError("bootsel did not report the controlled QEMU response")
        output = command_output(b"led status\n")
        if b"LED off" not in output:
            raise RuntimeError("LED status did not report the initial off state")
        blink_started = time.monotonic()
        output = command_output(b"led blink 100\n")
        if b"LED blink started" not in output:
            raise RuntimeError("led blink did not acknowledge the periodic worker")
        output = command_output(b"led status\n")
        if b"LED on" not in output and b"LED off" not in output:
            raise RuntimeError("led status did not respond while blinking")
        output = command_output(b"led off\n")
        if b"LED off" not in output or time.monotonic() - blink_started > 1.0:
            raise RuntimeError("led off did not stop blinking and return promptly")
        output = command_output(b"led blink off\n")
        if b"LED off" not in output:
            raise RuntimeError("led blink off did not stop the worker and turn off the LED")
        output = command_output(b"led blink 10\n")
        if b"invalid blink interval" not in output:
            raise RuntimeError("out-of-range blink interval was not rejected")
        output = command_output(b"led on\n")
        if b"LED on" not in output:
            raise RuntimeError("LED on command did not update the simulated state")
        output = command_output(b"led status\n")
        if b"LED on" not in output:
            raise RuntimeError("LED status did not report the on state")
        output = command_output(b"led toggle\n")
        if b"LED off" not in output:
            raise RuntimeError("LED toggle did not update the simulated state")
        output = command_output(b"led toggle\n")
        if b"LED on" not in output:
            raise RuntimeError("LED toggle did not turn the simulated state back on")
        output = command_output(b"led off\n")
        if b"LED off" not in output:
            raise RuntimeError("LED off command did not update the simulated state")
        ps_harts = set()
        output = command_output(b"ps\n")
        if (b"ID STATE HART PRIORITY(hex) TICKS(hex)" not in output
                or not re.search(rb"1 Running [01] [0-9a-f]{16} [0-9a-f]{16}", output)):
            raise RuntimeError("ps did not report the running shell's hart")
        ps_harts.update(re.findall(rb"(?m)^\d+ Running ([01]) ", output))
        output = command_output(b"ticks\n")
        if not re.search(rb"ticks 0x[0-9a-f]{16}", output):
            raise RuntimeError("ticks did not report a 64-bit counter")
        output = command_output(b"fault cap\n")
        if b"fault cap: ERR_PERMISSION_DENIED" not in output:
            raise RuntimeError("fault cap did not report the kernel's missing-SEND denial")
        spin_started = time.monotonic()
        output = command_output(b"fault spin\n")
        if b"fault spin started" not in output:
            raise RuntimeError("fault spin worker did not acknowledge the compute loop")
        output = command_output(b"help\n")
        if help_text not in output or time.monotonic() - spin_started > 1.0:
            raise RuntimeError("shell did not remain responsive during the bounded spin")
        output = command_output(b"grant 6 2 SEND\n")
        if not re.search(rb"capability delegated, handle [0-7]", output):
            raise RuntimeError("grant did not delegate an attenuated SEND capability")
        output = command_output(b"grant 5 2 SEND\n")
        if b"grant denied: ERR_PERMISSION_DENIED" not in output:
            raise RuntimeError("grant did not report a source capability without GRANT")
        output = command_output(b"fault mem\n")
        if (not re.search(rb"Security violation: user access fault [57]", output)
                or b"fault task Terminated" not in output):
            raise RuntimeError("fault did not produce and report an isolated PMP exception")
        output = command_output(b"ps\n")
        if (not re.search(rb"2 Terminated - [0-9a-f]{16} [0-9a-f]{16}", output)):
            raise RuntimeError("ps did not report the terminated fault task")
        ps_harts.update(re.findall(rb"(?m)^\d+ Running ([01]) ", output))
        if ps_harts != {b"0", b"1"}:
            for _ in range(16):
                command_output(b"sleep 1\n")
                output = command_output(b"ps\n")
                ps_harts.update(re.findall(rb"(?m)^\d+ Running ([01]) ", output))
                if ps_harts == {b"0", b"1"}:
                    break
            if ps_harts != {b"0", b"1"}:
                raise RuntimeError("ps did not observe running tasks on both harts")
        output = command_output(b"sleep 1\n")
        times = re.findall(rb"(?:before|after ) 0x([0-9a-f]{16})", output)
        if len(times) != 2 or int(times[1], 16) < int(times[0], 16):
            raise RuntimeError("sleep did not report monotonic before and after ticks")
        output = command_output(b"sleep bad\n")
        if b"invalid sleep duration" not in output:
            raise RuntimeError("invalid sleep argument was not rejected")
        output = command_output(b"sleep\n")
        if b"invalid sleep duration" not in output:
            raise RuntimeError("missing sleep argument was not rejected")
        output = command_output(b"helx\x7fp\r\n")
        if help_text not in output or b"\b \b" not in output:
            raise RuntimeError("line editing or CRLF handling failed")
        output = command_output(b"fault\n")
        if b"fault task Terminated" not in output:
            raise RuntimeError("repeated fault command did not remain responsive")
        print("Dual-hart QEMU shell integration passed")
    except (BrokenPipeError, OSError, RuntimeError) as error:
        print(f"shell integration: {error}", file=sys.stderr)
        print(transcript.decode("utf-8", errors="replace"), file=sys.stderr)
        return 1
    finally:
        selector.close()
        if process.poll() is None:
            os.killpg(process.pid, signal.SIGTERM)
        process.wait()
    return 0


if __name__ == "__main__":
    sys.exit(main())
