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
        "timeout", "3s", "qemu-system-riscv64", "-machine", "virt", "-bios", "none",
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
        wait_prompt()
        output = command_output(b"help\n")
        if b"help ps ticks sleep <ms> fault led on|off|toggle|status" not in output:
            raise RuntimeError("help output is incomplete")
        output = command_output(b"led status\n")
        if b"LED off" not in output:
            raise RuntimeError("LED status did not report the initial off state")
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
        output = command_output(b"ps\n")
        if not re.search(rb"1 Running [0-9a-f]{16} [0-9a-f]{16}", output):
            raise RuntimeError("ps did not report the running shell")
        output = command_output(b"ticks\n")
        if not re.search(rb"ticks 0x[0-9a-f]{16}", output):
            raise RuntimeError("ticks did not report a 64-bit counter")
        output = command_output(b"fault\n")
        if (not re.search(rb"Security violation: user access fault [57]", output)
                or b"fault task Terminated" not in output):
            raise RuntimeError("fault did not produce and report an isolated PMP exception")
        output = command_output(b"ps\n")
        if not re.search(rb"2 Terminated [0-9a-f]{16} [0-9a-f]{16}", output):
            raise RuntimeError("ps did not report the terminated fault task")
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
        if (b"help ps ticks sleep <ms> fault led on|off|toggle|status" not in output
                or b"\b \b" not in output):
            raise RuntimeError("line editing or CRLF handling failed")
        output = command_output(b"fault\n")
        if b"fault task Terminated" not in output:
            raise RuntimeError("repeated fault command did not remain responsive")
        print("Interactive UART shell integration passed")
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
