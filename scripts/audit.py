#!/usr/bin/env python3
"""Run the audit gates and record only evidence observed in this run."""

import datetime
import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
REPORT = ROOT / "target" / "audit-report.md"
LOGS = ROOT / "target" / "audit-evidence"


def source_digest():
    digest = hashlib.sha256()
    sources = [
        ROOT / "Cargo.toml", ROOT / "Cargo.lock", ROOT / "rust-toolchain.toml",
        ROOT / "build.rs", ROOT / "linker-rp2350.ld",
        ROOT / "Makefile", ROOT / ".cargo" / "config.toml", ROOT / "README.md",
        *sorted((ROOT / "src").rglob("*")),
        *sorted((ROOT / "specs").rglob("*.md")),
        *sorted((ROOT / "docs").rglob("*.md")),
        *sorted((ROOT / "scripts").rglob("*.py")),
    ]
    for path in (path for path in sources if path.is_file()):
        name = path.relative_to(ROOT).as_posix().encode()
        content = path.read_bytes()
        digest.update(len(name).to_bytes(8, "big"))
        digest.update(name)
        digest.update(len(content).to_bytes(8, "big"))
        digest.update(content)
    return digest.hexdigest()


def code_mask(text):
    """Mask Rust comments and literals while preserving offsets and newlines."""
    masked = list(text)
    i = 0

    def clear(start, end):
        for pos in range(start, end):
            if text[pos] != "\n":
                masked[pos] = " "

    while i < len(text):
        start = i
        if text.startswith("//", i):
            end = text.find("\n", i)
            i = len(text) if end < 0 else end
        elif text.startswith("/*", i):
            i += 2
            depth = 1
            while i < len(text) and depth:
                if text.startswith("/*", i):
                    depth += 1
                    i += 2
                elif text.startswith("*/", i):
                    depth -= 1
                    i += 2
                else:
                    i += 1
            if depth:
                raise ValueError("unterminated Rust block comment")
        else:
            raw = re.match(r'(?:br|r)(#*)"', text[i:])
            if raw and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
                end_marker = '"' + raw.group(1)
                end = text.find(end_marker, i + raw.end())
                if end < 0:
                    raise ValueError("unterminated Rust raw string")
                i = end + len(end_marker)
            elif text[i] == '"' or (
                text[i] == "'"
                and re.match(r"'(?:[^'\\\n]|\\(?:.|u\{[0-9a-fA-F_]+\}))'", text[i:])
            ):
                quote = text[i]
                i += 1
                while i < len(text) and text[i] != quote:
                    i += 2 if text[i] == "\\" else 1
                if i == len(text):
                    raise ValueError("unterminated Rust literal")
                i += 1
            else:
                i += 1
                continue
        clear(start, i)
    return "".join(masked)


def source_metrics():
    blocks = 0
    sloc = 0
    for path in sorted((ROOT / "src").rglob("*.rs")):
        text = path.read_text(encoding="utf-8")
        masked = code_mask(text)
        lines = text.splitlines()
        # Physical nonblank lines other than line-comment-only lines. Raw
        # assembly and braces are included; this is not a logical statement count.
        sloc += sum(bool(line.strip()) and not line.lstrip().startswith("//") for line in lines)
        for match in re.finditer(r"\bunsafe\s*\{", masked):
            line = text.count("\n", 0, match.start())
            preceding = lines[max(0, line - 4) : line]
            if not any("// SAFETY:" in candidate for candidate in preceding):
                raise ValueError(f"{path.relative_to(ROOT)}:{line + 1}: missing SAFETY rationale")
            blocks += 1
    return sloc, blocks


def run(name, args, *, permit_warnings=False):
    print(f"[audit] {name}", flush=True)
    result = subprocess.run(
        args, cwd=ROOT, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT, text=True, errors="replace", check=False,
    )
    (LOGS / f"{name}.log").write_text(result.stdout, encoding="utf-8")
    if result.returncode:
        print("\n".join(result.stdout.splitlines()[-60:]), file=sys.stderr)
        raise RuntimeError(f"{name} failed with exit status {result.returncode}")
    warnings = warning_details({name: result.stdout})
    if warnings and not permit_warnings:
        raise RuntimeError(
            f"{name} emitted warnings (full output: {LOGS / f'{name}.log'}): "
            + "; ".join(warnings)
        )
    return result.stdout


def command_output(*args):
    result = subprocess.run(args, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                            text=True, check=False)
    return result.stdout.rstrip("\r\n") if result.returncode == 0 else None


def warning_details(outputs):
    warnings = []
    for name, output in outputs.items():
        lines = output.splitlines()
        for index, line in enumerate(lines):
            if not re.match(r"^\s*warning(?:\[[^]]+\])?:", line, re.IGNORECASE):
                continue
            details = [line.strip()]
            if "unsupported constructs" in line:
                for item in lines[index + 1 :]:
                    if re.match(r"^\s+- ", item):
                        details.append(item.strip())
                    elif details[1:] or item.strip():
                        break
            warnings.append(f"{name}: {'; '.join(details)}")
    return warnings


def kani_caveats(output, version):
    """Accept only the complete, known Kani 0.68.0 diagnostics."""
    lines = output.splitlines()
    caveats = []
    for index, line in enumerate(lines):
        if not re.match(r"^\s*warning(?:\[[^]]+\])?:", line, re.IGNORECASE):
            continue
        if not version.splitlines() or version.splitlines()[0] != (
                "Kani Rust Verifier 0.68.0 (cargo plugin)"):
            raise RuntimeError("Kani warnings require the exact verified 0.68.0 version")
        if line.strip() == "warning: use of an unstable feature":
            block = [item.strip() for item in lines[index + 1 : index + 7]]
            if (len(block) != 6
                    or block[:3] != ["--> <crate attribute>:1:12", "|",
                                     "1 | #![feature(register_tool)]"]
                    or not re.fullmatch(r"\|\s*\^+", block[3])
                    or block[4:] != ["|", "= note: requested on the command line with "
                                    "`--force-warn unstable-features`"]):
                raise RuntimeError("unrecognized Kani unstable-feature warning")
            caveats.append("register_tool")
        elif line.strip() == "warning: Found the following unsupported constructs:":
            items = []
            pos = index + 1
            while pos < len(lines) and lines[pos].strip():
                items.append(lines[pos].strip())
                pos += 1
            if (len(items) != 2 or set(items) != {
                    "- caller_location (1)", "- foreign function (1)"
            }):
                raise RuntimeError("unrecognized Kani unsupported constructs")
            caveats.extend(["caller_location", "foreign function"])
        elif line.strip() == (
                "warning: Kani currently does not support concurrency. "
                "The following constructs will be treated as sequential operations:"):
            items = []
            pos = index + 1
            while pos < len(lines) and re.match(r"^\s+- ", lines[pos]):
                items.append(lines[pos].strip())
                pos += 1
            names = {
                re.fullmatch(r"- (atomic_[a-z]+) \([1-9][0-9]*\)", item).group(1)
                for item in items
                if re.fullmatch(r"- (atomic_[a-z]+) \([1-9][0-9]*\)", item)
            }
            if names != {"atomic_load", "atomic_xadd", "atomic_cxchg"} or len(items) != len(names):
                raise RuntimeError("unrecognized Kani atomic-concurrency diagnostic")
            caveats.append("atomic concurrency")
        else:
            raise RuntimeError(f"unrecognized Kani warning: {line.strip()}")
    if len(caveats) != len(set(caveats)):
        raise RuntimeError("duplicate Kani warnings")
    return caveats


def check_kani_origins(output):
    """Fail closed unless Kani's codegen diagnostics identify only core panic paths."""
    caller = False
    foreign = False
    for line in output.splitlines():
        if "codegen_unimplemented:" in line:
            match = re.search(r"codegen_unimplemented: caller_location at (/\S+):(\d+)\s*$",
                              line)
            if (not match or not match.group(1).endswith(
                    "/lib/rustlib/src/rust/library/core/src/panic/location.rs")
                    or "kestrel::" in line):
                raise RuntimeError("unsupported construct outside the approved core panic path")
            caller = True
        if "codegen_ffi_unsupported" in line:
            match = re.search(r'fn_name="([^"]+)", loc=Loc \{ file: "([^"]+)", '
                              r'function: Some\("([^"]+)"\)', line)
            if (not match or not re.fullmatch(
                    r"_RNvC[A-Za-z0-9]+_7___rustc17rust_begin_unwind", match.group(1))
                    or not match.group(2).endswith(
                        "/lib/rustlib/src/rust/library/core/src/panicking.rs")
                    or match.group(3) != "core::panicking::panic_nounwind_fmt::runtime"
                    or "kestrel::" in line):
                raise RuntimeError("unsupported foreign function outside the approved core panic path")
            foreign = True
    if not caller or not foreign:
        raise RuntimeError("Kani did not provide both required unsupported-construct origins")


def verify_kani_warnings(verification, diagnostics, version):
    phases = {
        "verify": kani_caveats(verification, version),
        "kani-diagnostics": kani_caveats(diagnostics, version),
    }
    if any("caller_location" in caveats or "foreign function" in caveats
           for caveats in phases.values()):
        check_kani_origins(diagnostics)
    return phases


def main():
    LOGS.mkdir(parents=True, exist_ok=True)
    REPORT.unlink(missing_ok=True)
    makefile = (ROOT / "Makefile").read_text(encoding="utf-8")
    shell_test = (ROOT / "scripts" / "test_shell.py").read_text(encoding="utf-8")
    if "-smp 2" not in makefile or '"-smp", "2"' not in shell_test:
        raise RuntimeError("QEMU test commands must use the dual-hart machine configuration")
    before = source_digest()
    sloc, blocks = source_metrics()
    run("fmt", ["cargo", "fmt", "--check"])
    run("lint", ["make", "lint"])
    test_output = run("test", ["make", "test"])
    if "Dual-hart QEMU shell integration passed" not in test_output:
        raise RuntimeError("QEMU shell integration did not confirm both harts scheduled tasks")
    match = re.search(r"Running (\d+) tests", test_output)
    passed = len(re.findall(r"\[ok\]", test_output))
    if not match or int(match.group(1)) != passed or not passed:
        raise RuntimeError("QEMU test count does not match the observed passing results")
    run("rv32", ["make", "check-rv32"])
    run("uf2-tests", ["python3", "-m", "unittest", "discover", "-s", "scripts",
                      "-p", "test_elf2uf2.py", "-q"])
    run("rp2350", ["make", "build-rp2350"])
    kani = run("kani-version", ["cargo", "kani", "--version"]).strip()
    verification = run("verify", ["make", "verify"], permit_warnings=True)
    diagnostics = run("kani-diagnostics", ["cargo", "kani", "--only-codegen", "--debug"],
                      permit_warnings=True)
    phase_caveats = verify_kani_warnings(verification, diagnostics, kani)
    harnesses = re.findall(r"^Checking harness (.+?)\.\.\.$", verification, re.MULTILINE)
    summary = re.search(
        r"Complete - (\d+) successfully verified harnesses, (\d+) failures, (\d+) total\.",
        verification,
    )
    successes = len(re.findall(r"^VERIFICATION:- SUCCESSFUL\s*$", verification, re.MULTILINE))
    if (not summary or not harnesses or len(set(harnesses)) != len(harnesses)
            or int(summary.group(1)) != len(harnesses)
            or int(summary.group(2)) != 0
            or int(summary.group(3)) != len(harnesses)
            or successes != len(harnesses)):
        raise RuntimeError("Kani harness results do not match its successful summary")
    if source_digest() != before:
        raise RuntimeError("source changed during the audit; no report produced")

    epoch = os.environ.get("SOURCE_DATE_EPOCH")
    timestamp = datetime.datetime.fromtimestamp(
        int(epoch) if epoch is not None else datetime.datetime.now(datetime.timezone.utc).timestamp(),
        datetime.timezone.utc,
    ).isoformat(timespec="seconds")
    revision = command_output("git", "rev-parse", "--verify", "HEAD")
    status = command_output("git", "status", "--short") if revision else None
    if revision and status is None:
        raise RuntimeError("could not read Git working-tree status")
    version = run("rust-version", ["rustc", "--version"]).strip()
    qemu = run("qemu-version", ["qemu-system-riscv64", "--version"]).strip()
    if not version or not kani or not qemu:
        raise RuntimeError("could not record tool versions")
    descriptions = {
        "register_tool": "Kani 0.68.0 injects `register_tool` and forces the unstable-feature warning.",
        "caller_location": "Kani reports unsupported `caller_location` in `core/src/panic/location.rs`.",
        "foreign function": "Kani reports unsupported `rust_begin_unwind` in `core/src/panicking.rs`.",
        "atomic concurrency": "Kani 0.68.0 treats atomic operations sequentially and does not model concurrent hart interleavings.",
    }
    caveats = [name for name in descriptions
               if any(name in observed for observed in phase_caveats.values())]
    report = [
        "# Audit evidence report", "",
        f"- Date (UTC): {timestamp}",
        f"- Git commit: {revision or 'unavailable (not a Git checkout)'}",
        f"- Git working tree: {('modified' if status else 'clean') if revision else 'unavailable'}",
        f"- Source snapshot SHA-256: `{before}`",
        f"- Rust: `{version}`",
        f"- Kani: `{kani.replace(chr(10), '; ')}`",
        f"- QEMU: `{qemu.splitlines()[0]}`",
        f"- RV64 QEMU tests: {passed} passed.",
        f"- Kernel Rust SLOC: {sloc} physical nonblank, non-line-comment-only lines, including embedded assembly.",
        f"- Explicit Rust unsafe blocks: {blocks}, including tests and conditional targets; each has a nearby SAFETY comment.",
        "- Gates: formatting, Clippy RV64/RV32/RP2350, QEMU RV64 tests, RV32 and RP2350 builds, UF2 packaging and Kani passed.",
        "- Kani uses bounded host models and stubs; it does not prove hardware, assembly or unmodeled behavior.",
        "", "## Git status", "", "```text",
        status if status else ("(clean)" if revision else "(unavailable)"), "```",
        "", "## Kani harnesses", "",
        *[f"- `{name}`" for name in sorted(harnesses)],
        "", "## Tool caveats", "",
        *([f"- {descriptions[name]} Observed in: "
           + ", ".join(f"`{phase}`" for phase, observed in phase_caveats.items()
                       if name in observed) + "."
           for name in caveats] if caveats else ["- None observed."]),
        "- Unsupported constructs fail verification if reachable within the checked model and bounds.",
        "- The diagnostic-only codegen run checks reported source locations; it is not a call-graph proof.",
        "", "## Other warnings", "", "- None observed.",
        "", "Full command output is retained in `audit-evidence/` next to this report.",
        "See `specs/traceability.md` and `docs/safety-manual.md` for coverage and assumptions.",
        "",
    ]
    REPORT.write_text("\n".join(report), encoding="utf-8")
    print(f"[audit] report: {REPORT.relative_to(ROOT)}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, ValueError) as error:
        print(f"audit: {error}", file=sys.stderr)
        sys.exit(1)
