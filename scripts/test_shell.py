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
PROMPT = b"\x1b[36mkestrel>\x1b[0m "
ANSI_ESCAPE = re.compile(rb"\x1b\[[0-?]*[ -/]*[@-~]")


def strip_ansi(value):
    return ANSI_ESCAPE.sub(b"", value)


def main():
    command = [
        "timeout", "3s", "qemu-system-riscv64", "-accel", "tcg,thread=multi",
        "-machine", "virt", "-smp", "2",
        "-bios", "none",
        "-nographic", "-kernel", "target/riscv64gc-unknown-none-elf/debug/kestrel",
    ]
    def start_qemu():
        process = subprocess.Popen(
            command, cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT, start_new_session=True,
        )
        selector = selectors.DefaultSelector()
        selector.register(process.stdout, selectors.EVENT_READ)
        return process, selector

    process, selector = start_qemu()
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

    def wait_for_text(needle, timeout=1.5):
        nonlocal buffered
        deadline = time.monotonic() + timeout
        while needle not in buffered:
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not selector.select(remaining):
                raise RuntimeError(f"timed out waiting for {needle!r}")
            data = os.read(process.stdout.fileno(), 4096)
            if not data:
                raise RuntimeError("QEMU exited while waiting for monitor output")
            buffered += data
            transcript.extend(data)

    def command_output(command_bytes, preserve_ansi=False):
        process.stdin.write(command_bytes)
        process.stdin.flush()
        output = wait_prompt()
        return output if preserve_ansi else strip_ansi(output)

    def restart_qemu():
        nonlocal process, selector, buffered, transcript
        if process.poll() is None:
            os.killpg(process.pid, signal.SIGTERM)
        process.wait()
        selector.close()
        process, selector = start_qemu()
        buffered = b""
        transcript = bytearray()
        boot_output = wait_prompt()
        if (b"SMP hart 0 running task" not in boot_output
                or b"SMP hart 1 running task" not in boot_output
                or b"Kestrel Microkernel v0.1.0 | RISC-V SMP | PMP Isolation"
                not in boot_output):
            raise RuntimeError("both harts did not start scheduling user tasks")

    try:
        boot_output = wait_prompt()
        if (b"SMP hart 0 running task" not in boot_output
                or b"SMP hart 1 running task" not in boot_output
                or b"Kestrel Microkernel v0.1.0 | RISC-V SMP | PMP Isolation" not in boot_output):
            raise RuntimeError("both harts did not start scheduling user tasks")
        output = command_output(b"help\n")
        if (b"COMANDO" not in output or "DESCRIPCIÓN".encode() not in output
                or b"[SISTEMA]" not in output
                or b"[SEGURIDAD Y CAPACIDADES]" not in output
                or b"[PRUEBAS DE FALLO]" not in output or b"[HARDWARE]" not in output
                or b"caps [task_id]" not in output
                or b"grant <slot> <task> <rights>" not in output
                or b"led blink <ms>|blink off" not in output
                or b"uptime" not in output or b"mon [segundos]" not in output
                or b"i2c scan" not in output or b"bench ipc [N]" not in output
                or b"stress smp [N]" not in output or b"dmesg" not in output
                or b"write <name> <text>" not in output):
            raise RuntimeError("help output is incomplete")
        command_names = (
            b"help", b"clear", b"ps", b"ticks", b"uptime", b"mon [segundos]",
            b"sleep <ms>", b"sysinfo",
            b"caps [task_id]", b"pmp [task_id]", b"grant <slot> <task> <rights>",
            b"fault [mem|cap|spin]", b"led on|off|toggle", b"led status",
            b"led blink <ms>|blink off", b"i2c scan", b"bootsel",
            b"bench ipc [N]", b"stress smp [N]",
            b"ls", b"cat <name>", b"write <name> <text>", b"rm <name>", b"dmesg",
        )
        help_rows = [
            line for line in output.splitlines()
            if len(line) > 30 and any(line.startswith(name) for name in command_names)
        ]
        pmp_row = next((row for row in help_rows if row.startswith(b"pmp [task_id]")), b"")
        if (len(help_rows) != len(command_names)
                or any(len(row) < 31 or row[30:31] == b" " for row in help_rows)
                or pmp_row[30:] != b"Inspecciona regiones PMP"):
            raise RuntimeError("help descriptions are not aligned to the 30-character column")
        output = command_output(b"help grant\n")
        if (b"Uso: grant <slot> <target_task_id> <rights>" not in output
                or "Descripción:".encode() not in output
                or b"SYS_CAP_GRANT" not in output
                or b"grant 3 4 R" not in output):
            raise RuntimeError("help grant did not show usage, description and example")
        output = command_output(b"help fault\n")
        if (b"Uso: fault [mem|cap|spin]" not in output
                or b"fault cap" not in output
                or b"fault spin" not in output):
            raise RuntimeError("help fault did not show usage and practical examples")
        output = command_output(b"help inexistente\n")
        if b"Comando desconocido" not in output or b"ejecuta help" not in output:
            raise RuntimeError("unknown detailed-help command was not handled cleanly")
        output = command_output(b"help gra\t\n")
        if (b"help grant" not in output
                or b"Uso: grant <slot> <target_task_id> <rights>" not in output):
            raise RuntimeError("Tab did not complete a help subcommand")
        restart_qemu()
        if b"boot\r\n" not in command_output(b"dmesg\n"):
            raise RuntimeError("dmesg did not record boot")
        if b"file not found" not in command_output(b"cat missing\n"):
            raise RuntimeError("cat did not report a missing file")
        if b"OK\r\n" not in command_output(b"write note hello there\n"):
            raise RuntimeError("write did not create a file")
        if b"note 11\r\n" not in command_output(b"ls\n"):
            raise RuntimeError("ls did not report the file size")
        if b"hello there\r\n" not in command_output(b"cat note\n"):
            raise RuntimeError("cat did not return the file content")
        if b"OK\r\n" not in command_output(b"write note revised\n"):
            raise RuntimeError("write did not replace the file")
        if b"revised\r\n" not in command_output(b"cat note\n"):
            raise RuntimeError("cat did not return the overwritten content")
        for bad in (b"write bad/name x\n", b"write note \n", b"cat invalid/name\n",
                    b"write abcdefghijklmnop x\n"):
            if b"invalid" not in command_output(bad):
                raise RuntimeError("storage accepted an invalid name or value")
        if b"revised\r\n" not in command_output(b"cat note\n"):
            raise RuntimeError("invalid write changed an existing file")
        if b"write note\r\n" not in command_output(b"dmesg\n"):
            raise RuntimeError("dmesg did not record file writes")
        if b"OK\r\n" not in command_output(b"rm note\n"):
            raise RuntimeError("rm did not remove the file")
        if b"file not found" not in command_output(b"cat note\n"):
            raise RuntimeError("removed file remained readable")
        restart_qemu()
        for i in range(8):
            if b"OK\r\n" not in command_output(f"write f{i} value\n".encode()):
                raise RuntimeError("storage failed before eight files")
        if b"file table full" not in command_output(b"write extra value\n"):
            raise RuntimeError("storage failed to reject a full file table")
        if b"OK\r\n" not in command_output(b"write f0 replaced\n"):
            raise RuntimeError("storage could not overwrite a full table")
        if b"OK\r\n" not in command_output(b"rm f1\n"):
            raise RuntimeError("storage could not remove a file from a full table")
        if b"OK\r\n" not in command_output(b"write extra value\n"):
            raise RuntimeError("storage did not reuse a removed file slot")
        restart_qemu()
        for invalid in (b"bench ipc 0\n", b"bench ipc 5001\n",
                        b"stress smp -1\n", b"stress smp 3 extra\n"):
            if b"usage:" not in command_output(invalid):
                raise RuntimeError("benchmark or stress accepted invalid iteration count")
        output = command_output(b"bench ipc 20\n")
        if (b"shell iterations: 20" not in output
                or b"worker acknowledged: 20" not in output
                or not re.search(rb"elapsed us: [0-9]+", output)
                or not re.search(rb"mean round-trip us: [0-9]+", output)
                or b"integrity errors: 0" not in output
                or b"timeouts: 0" not in output or b"status: OK" not in output):
            raise RuntimeError(f"IPC benchmark failed: {output!r}")
        elapsed = int(re.search(rb"elapsed us: ([0-9]+)", output).group(1))
        mean = int(re.search(rb"mean round-trip us: ([0-9]+)", output).group(1))
        if elapsed == 0 or mean != elapsed // 20:
            raise RuntimeError("IPC benchmark timing conversion is inconsistent")
        output = command_output(b"stress smp 200\n")
        if (b"shell iterations: 200" not in output
                or b"worker acknowledged: 200" not in output
                or b"integrity errors: 0" not in output
                or b"timeouts: 0" not in output
                or b"observed hart mask: 3" not in output
                or b"status: OK" not in output):
            raise RuntimeError(f"SMP stress failed: {output!r}")
        output = command_output(b"dmesg\n")
        if b"bench ipc\r\n" not in output or b"stress smp\r\n" not in output:
            raise RuntimeError("benchmark and stress events were not logged")
        output = command_output(b"bench ipc 5\n")
        if b"shell iterations: 5" not in output or b"status: OK" not in output:
            raise RuntimeError("benchmark did not recover after stress")
        output = command_output(b"led blink 100\n")
        if b"LED blink started" not in output:
            raise RuntimeError("blink did not start before benchmark")
        output = command_output(b"bench ipc 5\n")
        if b"status: OK" not in output:
            raise RuntimeError("benchmark failed while blinking")
        output = command_output(b"led blink off\n")
        if b"LED off" not in output:
            raise RuntimeError("worker did not resume after benchmark")
        output = command_output(b"ps\n")
        if not re.search(rb"(?m)^4 (?:Ready|Running|Blocked) ", output):
            raise RuntimeError("worker did not survive benchmark and stress")
        restart_qemu()
        output = command_output(b"clear\n", preserve_ansi=True)
        if b"\x1b[2J\x1b[H" not in output:
            raise RuntimeError("clear did not emit the ANSI clear-screen and home sequence")
        restart_qemu()
        output = command_output(b"sysinfo\n")
        if (b"ARCH        RV64" not in output
                or b"PLATFORM    QEMU" not in output
                or b"PMP         TOR" not in output
                or not re.search(rb"TIMER_HZ    0000000000989680", output)
                or b"Harts: 2/2 active" not in output):
            raise RuntimeError("sysinfo did not report the QEMU system configuration")
        restart_qemu()
        output = command_output(b"uptime\n")
        if (not re.search(rb"Uptime: [0-9]{2,}:[0-9]{2}:[0-9]{2}\.[0-9]{3}", output)
                or not re.search(
                    rb"CPU active: H0 [0-9]{1,3}% H1 [0-9]{1,3}% AVG [0-9]{1,3}%",
                    output,
                )):
            raise RuntimeError("uptime did not print elapsed time and both hart loads")
        restart_qemu()
        monitor_started = time.monotonic()
        output = command_output(b"mon 1\n")
        monitor_elapsed = time.monotonic() - monitor_started
        if (b"MONITOR sample" not in output
                or b"Hart 0 active=" not in output
                or b"Hart 1 active=" not in output
                or b"TASK " not in output
                or b"monitor complete" not in output
                or monitor_elapsed < 0.8):
            raise RuntimeError("mon 1 did not complete a responsive one-second load sample")
        process.stdin.write(b"mon 3\n")
        process.stdin.flush()
        wait_for_text(b"monitoring; press q or Ctrl+C to stop")
        process.stdin.write(b"q")
        process.stdin.flush()
        output = wait_prompt()
        if b"monitor stopped" not in output:
            raise RuntimeError("mon did not stop when q was pressed")
        process.stdin.write(b"mon 3\n")
        process.stdin.flush()
        wait_for_text(b"monitoring; press q or Ctrl+C to stop")
        process.stdin.write(b"\x03")
        process.stdin.flush()
        output = wait_prompt()
        if b"monitor stopped" not in output:
            raise RuntimeError("mon did not stop when Ctrl+C was pressed")
        restart_qemu()
        output = command_output(b"caps\n")
        if (b"Endpoint" not in output or b"Fault" not in output
                or b"SYSINFO|REBOOT" not in output or b"SEND|RECV" not in output):
            raise RuntimeError("caps did not list the shell's occupied capabilities and rights")
        if b"SEND|RECV|GRANT" not in output:
            raise RuntimeError("caps did not show the delegable GPIO capability")
        if not re.search(rb"3 Endpoint\\s+5\\s+SEND\\|RECV", output):
            raise RuntimeError("shell CSpace did not expose the i2c_server IPC endpoint")
        output = command_output(b"pmp\n")
        if b"40090000" in output:
            raise RuntimeError("shell PMP output exposed I2C0 MMIO")
        output = command_output(b"i2c scan\n")
        if (b"I2C scan" not in output or b"0x3C" not in output or b"0x68" not in output
                or b"No I2C devices found" in output):
            raise RuntimeError("i2c scan did not return the deterministic QEMU devices")
        if b"i2c scan\r\n" not in command_output(b"dmesg\n"):
            raise RuntimeError("i2c scan was not logged")
        output = command_output(b"caps 3\n")
        if b"Endpoint" not in output or b"TASK 3" not in output or not re.search(
                rb"0000000000000001", output):
            raise RuntimeError("caps 3 did not inspect gpio_server's CSpace")
        output = command_output(b"caps 9\n")
        if b"invalid task id" not in output:
            raise RuntimeError("caps did not reject an out-of-range task ID")
        restart_qemu()
        output = command_output(b"pmp\n")
        if (not re.search(rb"1 .* TOR R-X", output)
                or not re.search(rb"3 .* TOR RW-", output)
                or not re.search(rb"5 .* NAPOT ---", output)):
            raise RuntimeError("pmp did not list the shell's active protection regions")
        restart_qemu()
        output = command_output(b"pmp 3\n")
        if b"TASK 3" not in output or not re.search(rb"3 .* TOR RW-", output):
            raise RuntimeError("pmp 3 did not inspect gpio_server's active writable region")
        restart_qemu()
        output = command_output(b"pmp 9\n")
        if b"invalid task id" not in output:
            raise RuntimeError("pmp did not reject an out-of-range task ID")
        restart_qemu()
        output = command_output(b"bootsel\n")
        if b"BOOTSEL unsupported on this platform" not in output:
            raise RuntimeError("bootsel did not report the controlled QEMU response")
        restart_qemu()
        blink_started = time.monotonic()
        output = command_output(b"led blink 100\n")
        if b"LED blink started" not in output:
            raise RuntimeError("led blink did not acknowledge the periodic worker")
        output = command_output(b"led status\n")
        if b"LED on" not in output and b"LED off" not in output:
            raise RuntimeError("led status did not respond while blinking")
        off_started = time.monotonic()
        output = command_output(b"led off\n")
        if b"LED off" not in output or time.monotonic() - off_started > 1.0:
            raise RuntimeError("led off did not stop blinking and return promptly")
        restart_qemu()
        output = command_output(b"led blink 100\n")
        if b"LED blink started" not in output:
            raise RuntimeError("led blink did not acknowledge the periodic worker")
        output = command_output(b"led blink off\n")
        if b"LED off" not in output:
            raise RuntimeError("led blink off did not stop the worker and turn off the LED")
        output = command_output(b"led blink 10\n")
        if b"invalid blink interval" not in output:
            raise RuntimeError("out-of-range blink interval was not rejected")
        restart_qemu()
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
        restart_qemu()
        raw_output = command_output(b"ps\n", preserve_ansi=True)
        output = strip_ansi(raw_output)
        if (b"ID STATE HART PRIORITY(hex) TICKS(hex)" not in output
                or not re.search(rb"1 Running [01] [0-9a-f]{16} [0-9a-f]{16}", output)):
            raise RuntimeError("ps did not report the running shell's hart")
        if b"\x1b[32mRunning\x1b[0m" not in raw_output:
            raise RuntimeError("ps did not color the Running state")
        restart_qemu()
        output = command_output(b"ticks\n")
        if not re.search(rb"ticks 0x[0-9a-f]{16}", output):
            raise RuntimeError("ticks did not report a 64-bit counter")
        restart_qemu()
        output = command_output(b"fault cap\n")
        if b"fault cap: ERR_PERMISSION_DENIED" not in output:
            raise RuntimeError("fault cap did not report the kernel's missing-SEND denial")
        spin_started = time.monotonic()
        output = command_output(b"fault spin\n")
        if b"fault spin started" not in output:
            raise RuntimeError("fault spin worker did not acknowledge the compute loop")
        output = command_output(b"ticks\n")
        if not re.search(rb"ticks 0x[0-9a-f]{16}", output) or time.monotonic() - spin_started > 1.0:
            raise RuntimeError("shell did not remain responsive during the bounded spin")
        restart_qemu()
        output = command_output(b"grant 6 2 SEND\n")
        if not re.search(rb"capability delegated, handle [0-7]", output):
            raise RuntimeError("grant did not delegate an attenuated SEND capability")
        output = command_output(b"grant 5 2 SEND\n")
        if b"grant denied: ERR_PERMISSION_DENIED" not in output:
            raise RuntimeError("grant did not report a source capability without GRANT")
        restart_qemu()
        output = command_output(b"fault mem\n")
        if (not re.search(rb"Security violation: user access fault [57]", output)
                or b"fault task Terminated" not in output):
            raise RuntimeError("fault did not produce and report an isolated PMP exception")
        restart_qemu()
        restart_qemu()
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
        restart_qemu()
        output = command_output(b"tickx\x7fs\n")
        if b"ticks 0x" not in output or b"\b \b" not in output:
            raise RuntimeError("line editing or CRLF handling failed")
        output = command_output(b"sysi\t\n")
        if b"ARCH        RV64" not in output:
            raise RuntimeError("Tab did not complete the unique sysinfo command")
        output = command_output(b"i2c\t\n")
        if b"0x3C" not in output or b"0x68" not in output:
            raise RuntimeError("Tab did not complete the i2c scan command")
        output = command_output(b"c\t")
        if b"Commands: help clear ps ticks" not in output:
            raise RuntimeError("Tab did not list matching command choices")
        output = command_output(b"\x03")
        if b"^C" not in output:
            raise RuntimeError("Ctrl+C did not cancel the edited command")
        output = command_output(b"fault\x03")
        if b"^C" not in output or b"fault task Terminated" in output:
            raise RuntimeError("Ctrl+C executed instead of cancelling the current line")
        process.stdin.write(b"tic\x0c")
        process.stdin.flush()
        output = wait_prompt()
        if b"\x1b[2J\x1b[H" not in output or b"tic" not in output:
            raise RuntimeError("Ctrl+L did not clear the screen and preserve the edit buffer")
        output = command_output(b"ks\n")
        if b"ticks 0x" not in output:
            raise RuntimeError("the line preserved across Ctrl+L was not editable")
        output = command_output(b"sleep bad\n")
        if b"invalid sleep duration" not in output:
            raise RuntimeError("sleep did not execute before history navigation")
        process.stdin.write(b"\x1b[A")
        process.stdin.flush()
        wait_prompt()
        output = command_output(b"\n")
        if b"invalid sleep duration" not in output:
            raise RuntimeError("pressing Enter did not execute the recalled command")
        process.stdin.write(b"\x1b[A")
        process.stdin.flush()
        wait_prompt()
        process.stdin.write(b"\x1b[A")
        process.stdin.flush()
        wait_prompt()
        process.stdin.write(b"\x1b[B")
        process.stdin.flush()
        wait_prompt()
        output = command_output(b"\n")
        if b"invalid sleep duration" not in output:
            raise RuntimeError("Down arrow did not advance to the newer history entry")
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
