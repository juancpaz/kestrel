import re
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import audit


REGISTER_TOOL_WARNING = """\
warning: use of an unstable feature
 --> <crate attribute>:1:12
  |
1 | #![feature(register_tool)]
  |            ^^^^^^^^^^^^^
  |
  = note: requested on the command line with `--force-warn unstable-features`

"""
UNSUPPORTED_WARNING = """\
warning: Found the following unsupported constructs:
             - caller_location (1)
             - foreign function (1)

         Verification will fail if one or more of these constructs is reachable.
         See https://model-checking.github.io/kani/rust-feature-support.html for more details.

"""
KANI_VERSION = "Kani Rust Verifier 0.68.0 (cargo plugin)\nCBMC 6.11.0"
ORIGINS = """\
DEBUG codegen_unimplemented: caller_location at /rust/lib/rustlib/src/rust/library/core/src/panic/location.rs:181
DEBUG codegen_ffi_unsupported, fn_name="_RNvCskSgPeDzUGbv_7___rustc17rust_begin_unwind", loc=Loc { file: "/rust/lib/rustlib/src/rust/library/core/src/panicking.rs", function: Some("core::panicking::panic_nounwind_fmt::runtime"), start_line: 110 }
"""


class AuditTests(unittest.TestCase):
    def test_mask_excludes_comments_and_literals_but_preserves_offsets(self):
        source = '''// unsafe { in comment
/* outer /* unsafe { nested */ end */
let a = "unsafe { in string";
let b = r##"unsafe { in raw string"##;
let lifetime: &'static str = "value";
unsafe { operation() }
'''
        masked = audit.code_mask(source)
        matches = list(re.finditer(r"\bunsafe\s*\{", masked))
        self.assertEqual(len(masked), len(source))
        self.assertEqual(len(matches), 1)
        self.assertEqual(source[:matches[0].start()].count("\n"), 5)

    def test_missing_safety_comment_fails_metrics(self):
        old_root = audit.ROOT
        try:
            with tempfile.TemporaryDirectory() as directory:
                audit.ROOT = Path(directory)
                source = audit.ROOT / "src"
                source.mkdir()
                (source / "test.rs").write_text("fn f() { unsafe { f() } }\n")
                with self.assertRaisesRegex(ValueError, "missing SAFETY"):
                    audit.source_metrics()
        finally:
            audit.ROOT = old_root

    def test_unsupported_constructs_are_included_in_warning(self):
        output = ("warning: Found the following unsupported constructs:\n"
                  "  - caller_location (1)\n"
                  "  - foreign function (1)\n\n"
                  "Checking harness example...\n")
        self.assertEqual(
            audit.warning_details({"verify": output}),
            ["verify: warning: Found the following unsupported constructs:; "
             "- caller_location (1); - foreign function (1)"],
        )

    def test_successful_command_with_warning_fails_audit(self):
        old_logs = audit.LOGS
        try:
            with tempfile.TemporaryDirectory() as directory:
                audit.LOGS = Path(directory)
                result = unittest.mock.Mock(returncode=0, stdout="WARNING: tool warning\n")
                with patch.object(audit.subprocess, "run", return_value=result):
                    with self.assertRaisesRegex(RuntimeError, "emitted warnings"):
                        audit.run("verify", ["make", "verify"])
                self.assertEqual(
                    (audit.LOGS / "verify.log").read_text(),
                    "WARNING: tool warning\n",
                )
        finally:
            audit.LOGS = old_logs

    def test_exact_known_warnings_are_limited_to_kani_068(self):
        output = REGISTER_TOOL_WARNING + UNSUPPORTED_WARNING
        self.assertEqual(
            audit.kani_caveats(output, KANI_VERSION),
            ["register_tool", "caller_location", "foreign function"],
        )
        for invalid in (
            "Kani Rust Verifier 0.68.1 (cargo plugin)",
            "Kani Rust Verifier 0.68.0-dev (cargo plugin)",
        ):
            with self.subTest(version=invalid), self.assertRaises(RuntimeError):
                audit.kani_caveats(output, invalid)

    def test_unknown_or_modified_warnings_are_rejected(self):
        for output in (
            REGISTER_TOOL_WARNING + "warning: another warning\n",
            REGISTER_TOOL_WARNING + REGISTER_TOOL_WARNING,
            REGISTER_TOOL_WARNING.replace("register_tool", "another_feature"),
            UNSUPPORTED_WARNING.replace("caller_location (1)", "caller_location (2)"),
            UNSUPPORTED_WARNING.replace(
                "- foreign function (1)",
                "- foreign function (1)\n             - inline assembly (1)",
            ),
        ):
            with self.subTest(output=output), self.assertRaises(RuntimeError):
                audit.kani_caveats(output, KANI_VERSION)

    def test_unsupported_origins_must_be_only_core_panic_paths(self):
        audit.check_kani_origins(ORIGINS)
        for output in (
            "",
            ORIGINS.splitlines()[0],
            ORIGINS.replace("/rust/lib/rustlib/src/rust/library/core/src/panic/location.rs",
                            "/workspace/kestrel/src/scheduler.rs"),
            ORIGINS.replace("rust_begin_unwind", "another_foreign_function"),
            ORIGINS + "DEBUG codegen_unimplemented: asm at kestrel/src/user.rs:1\n",
            ORIGINS + 'DEBUG codegen_ffi_unsupported, fn_name="other", loc=other\n',
        ):
            with self.subTest(output=output), self.assertRaises(RuntimeError):
                audit.check_kani_origins(output)

    def test_kani_phases_accept_distinct_approved_warnings(self):
        self.assertEqual(
            audit.verify_kani_warnings(
                UNSUPPORTED_WARNING, REGISTER_TOOL_WARNING + ORIGINS, KANI_VERSION
            ),
            {"verify": ["caller_location", "foreign function"],
             "kani-diagnostics": ["register_tool"]},
        )

    def test_kani_phases_accept_known_warnings_in_both_phases(self):
        warnings = REGISTER_TOOL_WARNING + UNSUPPORTED_WARNING
        expected = ["register_tool", "caller_location", "foreign function"]
        self.assertEqual(
            audit.verify_kani_warnings(warnings, warnings + ORIGINS, KANI_VERSION),
            {"verify": expected, "kani-diagnostics": expected},
        )

    def test_kani_phases_reject_unknown_warnings_versions_and_origins(self):
        for verification, diagnostics, version in (
            (UNSUPPORTED_WARNING + "warning: unexpected\n", REGISTER_TOOL_WARNING + ORIGINS,
             KANI_VERSION),
            (UNSUPPORTED_WARNING, REGISTER_TOOL_WARNING + ORIGINS + "warning: unexpected\n",
             KANI_VERSION),
            (UNSUPPORTED_WARNING, REGISTER_TOOL_WARNING + ORIGINS, "Kani 0.68.1"),
            (UNSUPPORTED_WARNING, REGISTER_TOOL_WARNING + ORIGINS.replace(
                "/rust/lib/rustlib/src/rust/library/core/src/panic/location.rs",
                "/workspace/kestrel/src/scheduler.rs"), KANI_VERSION),
            ("", UNSUPPORTED_WARNING + ORIGINS.replace(
                "core::panicking::panic_nounwind_fmt::runtime",
                "kestrel::panicking::runtime"), KANI_VERSION),
        ):
            with self.subTest(verification=verification, diagnostics=diagnostics, version=version):
                with self.assertRaises(RuntimeError):
                    audit.verify_kani_warnings(verification, diagnostics, version)

    def test_kani_phases_allow_absent_warnings(self):
        self.assertEqual(audit.verify_kani_warnings("", "", KANI_VERSION),
                         {"verify": [], "kani-diagnostics": []})
        self.assertEqual(
            audit.verify_kani_warnings("", REGISTER_TOOL_WARNING, KANI_VERSION),
            {"verify": [], "kani-diagnostics": ["register_tool"]},
        )

    def test_command_output_preserves_git_status_prefix(self):
        result = unittest.mock.Mock(returncode=0, stdout=" M scripts/audit.py\n")
        with patch.object(audit.subprocess, "run", return_value=result):
            self.assertEqual(audit.command_output("git", "status", "--short"),
                             " M scripts/audit.py")


if __name__ == "__main__":
    unittest.main()
