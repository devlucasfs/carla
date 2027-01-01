#!/usr/bin/env python3
"""Tests of the standard library: `run.py [name...]`.

`name.crl` has what it prints in `name.out`; `name.py` has a `main()` that returns both (the program can be a dict of files). With a `name.exit`, that is how the
program ends (0 without one), and what it writes in the standard error counts too. They are built
with the compiler of $CARLA (or `carla`) and the libraries of $HOME/.carla/libs, a few at a time.

`TARGET=wasm64-web run.py` does it with the web, in Node, without the ones of a processor or of threads.
"""
import importlib, os, pathlib, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = pathlib.Path(__file__).resolve().parent
DEFAULT = HERE.parent.parent / "default"
TARGET = os.environ.get("TARGET")
NOT_IN_THE_WEB = {"inline_asm", "parallel", "parallel_linalg", "peripherals", "register_methods", "registers", "threads", "bus", "embedded",
                  "nashj", "concepts", "ternary"}       # a shell, and integers of more than 64 bits


def load(name):
    if (HERE / f"{name}.crl").exists():
        return (HERE / f"{name}.crl").read_text(), (HERE / f"{name}.out").read_text()
    return importlib.import_module(name).main()


def run(name):
    code, want = load(name)
    with tempfile.TemporaryDirectory() as tmp:
        root = pathlib.Path(tmp)
        for folder in ("src", "core"): (root / folder).mkdir()
        for file, text in (code if isinstance(code, dict) else {"main": code}).items():
            (root / f"src/{file}.crl").write_text(text)
        shutil.copy(DEFAULT / "constexpr.lua", root / "core")
        for f in ("Sake", "target.eva"): shutil.copy(DEFAULT / f, root)
        build = subprocess.run([os.environ.get("CARLA", "carla"), "build", *(["-t", TARGET] if TARGET else [])], cwd=root, capture_output=True, text=True, timeout=60)
        binary = next(root.glob("target/*/native-bin/program.wasm" if TARGET else "target/*/native-bin/bin"), None)
        if binary is None:
            return name, "didn't build\n" + (build.stdout + build.stderr)[-1500:]
        out = subprocess.run(["node", binary.with_name("carla.js"), binary] if TARGET else [binary], cwd=root, capture_output=True, timeout=30, input=b"")
    end = HERE / f"{name}.exit"
    ended = int(end.read_text()) if end.exists() else 0
    got = (out.stdout + (out.stderr if ended else b"")).decode(errors="replace")
    if out.returncode == ended and got == want: return name, None
    a, b = got.split("\n"), want.split("\n")
    at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
    line = lambda t: t[at] if at < len(t) else "<nothing>"
    return name, f"exit {out.returncode}, line {at + 1}\n  got  {line(a)}\n  want {line(b)}"


if __name__ == "__main__":
    sys.path.insert(0, str(HERE))
    names = sys.argv[1:] or sorted({f.stem for f in HERE.iterdir() if f.suffix in (".crl", ".py") and f.stem != "run"} - (NOT_IN_THE_WEB if TARGET else set()))
    with ThreadPoolExecutor(4) as pool:
        results = list(pool.map(run, names))
    for name, error in results: print(f"{'ok  ' if error is None else 'FAIL'} {name}" + (f": {error}" if error else ""))
    sys.exit(any(error for _, error in results))
