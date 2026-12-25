#!/usr/bin/env python3
"""run.py [--target T] [--times N] [--with "qemu-aarch64 -cpu max"] [--part i/n] [--keep dir] [name... or orders.py]

Builds each one of `programs.py` with $CARLA (or `carla`), runs it N times and compares what it writes and how
it ends. T is `auto` (this machine), or as in `target.eva`: `llvm`, `aarch64-linux`..."""
import argparse, os, pathlib, shlex, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from programs import all_programs
from orders import order_programs

DEFAULT = pathlib.Path(__file__).resolve().parents[2] / "default"
a = argparse.ArgumentParser(); a.add_argument("--target", default="auto"); a.add_argument("--times", type=int, default=3)
a.add_argument("--with", dest="under", default=""); a.add_argument("--jobs", type=int, default=5); a.add_argument("--part", default="0/1")
a.add_argument("--keep"); a.add_argument("names", nargs="*"); a = a.parse_args()


def run(item):
    name, (code, want, end) = item
    with tempfile.TemporaryDirectory() as tmp:
        root = pathlib.Path(a.keep, name) if a.keep else pathlib.Path(tmp)
        for folder in ("src", "core"): (root / folder).mkdir(parents=True, exist_ok=True)
        (root / "src/main.crl").write_text(code)
        shutil.copy(DEFAULT / "constexpr.lua", root / "core"); shutil.copy(DEFAULT / "Sake", root)
        target, *more = a.target.split()
        (root / "target.eva").write_text((DEFAULT / "target.eva").read_text().replace('"auto"', f'"{target}"'))
        try: build = subprocess.run([os.environ.get("CARLA", "carla"), "build", *more], cwd=root, capture_output=True, text=True, timeout=60)
        except subprocess.TimeoutExpired: return name, "the compiler didn't end"
        binary = next(root.glob("target/*/native-bin/bin*"), None)
        if binary is None: return name, "didn't build\n" + (build.stdout + build.stderr)[-1200:]
        for turn in range(a.times):
            try: out = subprocess.run([*shlex.split(a.under), binary], cwd=root, capture_output=True, timeout=float(os.environ.get("LIMIT", 40)), stdin=subprocess.DEVNULL)
            except subprocess.TimeoutExpired as e: return name, f"turn {turn}: didn't end, wrote {(e.stdout or b'')[:200]}"
            got = (out.stdout + out.stderr).decode(errors="replace")
            if out.returncode != end or got != want: return name, f"turn {turn}: exit {out.returncode}, want {end}\n  got  {got[:300]!r}\n  want {want[:300]!r}"
    return name, None


ORDERS = order_programs()
part, parts = map(int, a.part.split("/"))
todo = [i for i in all_programs().items() if not a.names or i[0] in a.names or i[0].rsplit("_", 1)[0] in a.names or "orders.py" in a.names and i[0] in ORDERS][part::parts]
with ThreadPoolExecutor(a.jobs) as pool: results = list(pool.map(run, todo))
bad = [(n, e) for n, e in results if e]
for n, e in bad: print("FAIL", n, e)
print(f"{len(results)} programs, {a.times} times each, {len(bad)} failed")
sys.exit(bool(bad))
