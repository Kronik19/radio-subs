#!/usr/bin/env python3
"""Runs the radio-subs Luau settings page against a stub ui_kit + VISE API.

Usage: python vise/tests/run_tests.py
Set LUAU to the luau executable if it is not on PATH.
"""
import os, pathlib, shutil, subprocess, sys, tempfile

here = pathlib.Path(__file__).resolve().parent
repo = here.parent.parent
script = repo / "vise" / "radio_subs_settings.luau"
luau = os.environ.get("LUAU") or shutil.which("luau")
if not luau:
    sys.exit("luau not found: set LUAU or add luau to PATH")
combined = "\n".join([
    (here / "ui_stub.luau").read_text(encoding="utf-8"),
    script.read_text(encoding="utf-8"),
    (here / "settings_driver.luau").read_text(encoding="utf-8"),
])
with tempfile.TemporaryDirectory() as tmp:
    path = pathlib.Path(tmp) / "radio_subs_settings_test.luau"
    path.write_text(combined, encoding="utf-8")
    proc = subprocess.run([luau, str(path)], text=True, capture_output=True)
    sys.stdout.write(proc.stdout)
    sys.stderr.write(proc.stderr)
    if proc.returncode != 0 or "LUAU_HARNESS_OK" not in proc.stdout:
        sys.exit(proc.returncode or 1)
print("luau tests: ok")
