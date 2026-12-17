"""release.yml's signing policy and publish's check of unsigned files.

The `Signing policy` step's own script, read from .github/workflows/release.yml, runs under bash
with the environment GitHub gives it: a pushed tag on MDM's repository with the SignPath token
chooses release-signing unless the repository variable RELEASE_SIGNING is exactly `off`, which
chooses none (an unsigned release). tools/release/check_signed.py --unsigned-ok, publish's check
for files built without SignPath, lets them through on MDM's repository only in that case.

    python -I -m unittest discover -s tools/release/tests -v
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "release.yml"
sys.path.insert(0, str(HERE.parent))
import check_signed  # noqa: E402

MDM = "anefzaoui/misterdownloadmanager"
BASH = shutil.which("bash")


def workflow() -> str:
    return WORKFLOW.read_text("utf-8").replace("\r\n", "\n")


def step_block(name: str) -> str:
    """A step of release.yml, from its `- name:` line to the next step or job."""
    text = workflow()
    m = re.search(rf"(?m)^( +)- name: {re.escape(name)}\n", text)
    if not m:
        raise AssertionError(f"no step {name!r} in release.yml")
    indent = m.group(1)
    end = re.compile(rf"(?m)^(?:{indent}- |{indent[:-2]}[a-z]|  [a-z][\w-]*:\n)")
    rest = text[m.end():]
    stop = end.search(rest)
    return m.group(0) + (rest[: stop.start()] if stop else rest)


def run_script(name: str) -> str:
    """A step's `run: |` script, without its indentation."""
    block = step_block(name)
    m = re.search(r"(?m)^( +)run: \|\n((?:\1  .*\n|\n)+)", block)
    if not m:
        raise AssertionError(f"step {name!r} has no `run: |` script")
    pad = len(m.group(1)) + 2
    return "".join(line[pad:] + "\n" for line in m.group(2).splitlines())


@unittest.skipUnless(BASH, "bash isn't on PATH (CI's ubuntu runner has it)")
class SigningPolicyStep(unittest.TestCase):
    """The step's script as written in release.yml, with a stand-in for version.py."""

    @classmethod
    def setUpClass(cls):
        cls.script = run_script("Signing policy")

    def choose(self, *, event="push", ref="refs/tags/v0.6.0", repo=MDM, token="set",
               unsigned="", release_signing=None, version="0.6.0") -> tuple[int, str, str]:
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            bin_dir = tmp / "bin"
            bin_dir.mkdir()
            # The script asks `python3 tools/release/version.py get`; the stand-in answers.
            shim = bin_dir / "python3"
            shim.write_text('#!/bin/sh\nprintf "%s\\n" "$FAKE_VERSION"\n', "utf-8", newline="\n")
            shim.chmod(0o755)
            script = tmp / "step.sh"
            script.write_text(self.script, "utf-8", newline="\n")
            output = tmp / "output"
            output.write_text("", "utf-8")
            env = {
                "PATH": f"{bin_dir.as_posix()}{os.pathsep}{os.environ.get('PATH', '')}",
                "FAKE_VERSION": version,
                "GITHUB_OUTPUT": output.as_posix(),
                "GITHUB_REPOSITORY": repo,
                "GITHUB_EVENT_NAME": event,
                "GITHUB_REF": ref,
                "GITHUB_SHA": "0" * 40,
                "TOKEN": token,
                "UNSIGNED": unsigned,
            }
            for key in ("SYSTEMROOT", "TEMP", "TMP"):
                if key in os.environ:
                    env[key] = os.environ[key]
            # GitHub gives an unset variable as an empty string: `${{ vars.X }}` is ''.
            env["RELEASE_SIGNING"] = release_signing if release_signing is not None else ""
            p = subprocess.run([BASH, "--noprofile", "--norc", "-eo", "pipefail", script.as_posix()],
                               env=env, capture_output=True, text=True, cwd=tmp)
            outputs = dict(line.split("=", 1) for line in output.read_text("utf-8").splitlines() if "=" in line)
            return p.returncode, outputs.get("policy", ""), p.stdout + p.stderr

    def test_tag_without_the_variable_is_release_signing(self):
        code, policy, _ = self.choose()
        self.assertEqual((code, policy), (0, "release-signing"))

    def test_tag_with_the_variable_off_is_none(self):
        code, policy, log = self.choose(release_signing="off")
        self.assertEqual((code, policy), (0, ""))
        self.assertIn("::warning::The repository variable RELEASE_SIGNING is off", log)

    def test_only_exactly_off_turns_signing_off(self):
        for value in ("", "on", "OFF", "Off", "false", "0", "no", " off", "off "):
            with self.subTest(value=value):
                code, policy, _ = self.choose(release_signing=value)
                self.assertEqual((code, policy), (0, "release-signing"))

    def test_run_by_hand_is_test_signing_or_unsigned(self):
        hand = dict(event="workflow_dispatch", ref="refs/heads/release/0.6.0")
        self.assertEqual(self.choose(**hand)[:2], (0, "test-signing"))
        self.assertEqual(self.choose(**hand, unsigned="true")[:2], (0, ""))
        self.assertEqual(self.choose(**hand, release_signing="off")[:2], (0, ""))

    def test_fork_and_missing_token_are_none_as_before(self):
        self.assertEqual(self.choose(repo="someone/fork")[:2], (0, ""))
        self.assertEqual(self.choose(token="")[:2], (0, ""))

    def test_tag_of_another_length_still_stops(self):
        code, policy, log = self.choose(version="0.6.10")
        self.assertEqual((code, policy), (1, ""))
        self.assertIn("is not 5 characters", log)


class UnsignedOk(unittest.TestCase):
    def test_mdm_repository_needs_the_variable_off(self):
        self.assertTrue(check_signed.unsigned_ok(MDM, "off")[0])
        for value in ("", "on", "OFF", "false", " off"):
            with self.subTest(value=value):
                self.assertFalse(check_signed.unsigned_ok(MDM, value)[0])

    def test_fork_publishes_as_before(self):
        self.assertTrue(check_signed.unsigned_ok("someone/fork", "")[0])

    def run_main(self, repo: str, value: str | None) -> subprocess.CompletedProcess:
        env = {k: v for k, v in os.environ.items() if k not in ("RELEASE_SIGNING", "GITHUB_REPOSITORY")}
        env["GITHUB_REPOSITORY"] = repo
        if value is not None:
            env["RELEASE_SIGNING"] = value
        return subprocess.run([sys.executable, "-I", str(HERE.parent / "check_signed.py"), "--unsigned-ok"],
                              env=env, capture_output=True, text=True)

    def test_command(self):
        self.assertEqual(self.run_main(MDM, "off").returncode, 0)
        self.assertEqual(self.run_main(MDM, None).returncode, 1)
        self.assertEqual(self.run_main(MDM, "").returncode, 1)
        self.assertEqual(self.run_main("someone/fork", None).returncode, 0)


class PublishSteps(unittest.TestCase):
    """publish checks every set of Windows files: signed ones for a signature, unsigned ones
    against RELEASE_SIGNING; the variable reaches both steps from the repository's variables."""

    def test_signed_check_unchanged(self):
        block = step_block("Every Windows program signed")
        self.assertIn("if: needs.signing.outputs.policy != ''", block)
        self.assertIn("run: python3 tools/release/check_signed.py dist", block)

    def test_unsigned_check(self):
        block = step_block("Unsigned only when chosen")
        self.assertIn("if: needs.signing.outputs.policy == ''", block)
        self.assertIn("RELEASE_SIGNING: ${{ vars.RELEASE_SIGNING }}", block)
        self.assertIn("run: python3 tools/release/check_signed.py --unsigned-ok", block)

    def test_policy_step_reads_the_variable(self):
        self.assertIn("RELEASE_SIGNING: ${{ vars.RELEASE_SIGNING }}", step_block("Signing policy"))


if __name__ == "__main__":
    unittest.main()
