#!/usr/bin/env python3
"""Builds and times every benchmark. Usage: benchmarks/run.py [--runs 10] [--quick] [--cache]

Compilers come from PATH; set CARLA to use another Carla binary. A language whose compiler
isn't installed is skipped. They are built in parallel, but run one at a time, pinned to one core.

With --cache, only Carla is built and timed again: the others reuse the times of an earlier
--cache run while their source, n, compiler and CPU governor are the same. Good for comparing
versions of Carla; for numbers to publish, run without it.
"""
import argparse, hashlib, json, math, os, shutil, statistics, subprocess, sys, tempfile, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
CARLA = os.path.abspath(os.environ["CARLA"]) if "CARLA" in os.environ else "carla"
# name -> (n, small n)
BENCHES = {
    # calls and recursion
    "fib": (40, 20), "ackermann": (11, 3), "tak": (11, 2), "nqueens": (14, 6), "fannkuch": (10, 5), "vm": (20_000_000, 100),
    # arithmetic
    "collatz": (2_000_000, 1000), "gcd": (2500, 50), "primes": (2_000_000, 1000), "modpow": (1_000_000, 100), "bignum": (12_000, 50), "ntt": (20, 6),
    # bytes
    "fnv": (300, 1), "crc32": (200, 1), "strsearch": (40, 1), "life": (300, 2), "base64": (200, 1), "lz": (40, 1),
    # sorting and searching
    "insertion": (40_000, 200), "quicksort": (4_000_000, 1000), "heapsort": (2_000_000, 1000), "bsearch": (1_000_000, 1000),
    "mergesort": (2_000_000, 1000), "radixsort": (5_000_000, 1000), "bst": (200_000, 1000),
    # arrays
    "sieve": (50_000_000, 1000), "sum": (500_000, 100), "matmul": (400, 20), "floyd": (500, 20),
    "knapsack": (1_000_000, 500), "lcs": (12_000, 100),
    # floating point
    "nbody": (200_000, 100), "mandelbrot": (1000, 50), "spectral": (1500, 50), "jacobi": (1000, 50), "lu": (700, 20),
    # memory with no pattern
    "chase": (10_000_000, 1000), "hashtable": (10_000_000, 1000), "bfs": (2000, 20), "unionfind": (1_500_000, 1000),
}
LANGS = {"Carla": ("crl", CARLA), "Go": ("go", "go"), "Rust": ("rs", "rustc"), "Zig": ("zig", "zig")}

CACHE = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "carla-benchmarks.json"


def cache_key(bench, lang, n):
    ext, tool = LANGS[lang]
    version = subprocess.run([tool, "version" if lang in ("Go", "Zig") else "--version"], capture_output=True, text=True).stdout
    governor = Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
    parts = [(HERE / bench / f"main.{ext}").read_text(), str(n), version, governor.read_text() if governor.exists() else ""]
    return f"{bench}/{lang}/" + hashlib.sha256("\0".join(parts).encode()).hexdigest()[:16]


def build(lang, src, out):
    """Returns the path of the binary."""
    if lang == "Carla":
        shutil.copytree(HERE.parent / "default", out, dirs_exist_ok=True)
        for sub, files in {"src": [src], "core": [out / "constexpr.lua"]}.items():
            (out / sub).mkdir(exist_ok=True)
            for f in files:
                shutil.copy(f, out / sub)
        cmd = [CARLA, "build"]
    else:
        out.mkdir(parents=True, exist_ok=True)
        exe = str(out / "bin")
        cmd = {
            "Go": ["go", "build", "-o", exe, str(src)],
            "Rust": ["rustc", "-C", "opt-level=3", "-o", exe, str(src)],
            "Zig": ["zig", "build-exe", "-O", "ReleaseFast", f"-femit-bin={exe}", str(src)],
        }[lang]
    p = subprocess.run(cmd, cwd=out, capture_output=True, text=True)
    found = [f for f in out.rglob("bin") if f.is_file()]
    if p.returncode or not found:
        sys.exit(f"{lang}: {src} failed to build\n{p.stdout}{p.stderr}")
    return found[0]


def run(exe, n):
    start = time.perf_counter()
    p = subprocess.run([exe], input=f"{n}\n".encode(), capture_output=True, check=True)
    return time.perf_counter() - start, p.stdout.replace(b"\0", b"").strip()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--runs", type=int, default=10)
    ap.add_argument("--only", nargs="+", choices=BENCHES, default=list(BENCHES), metavar="NAME")
    ap.add_argument("--quick", action="store_true", help="tiny inputs, only checks that everything works")
    ap.add_argument("--cache", action="store_true", help="reuse the times of the other languages")
    args = ap.parse_args()

    langs = [l for l, (_, tool) in LANGS.items() if shutil.which(tool)]
    with tempfile.TemporaryDirectory() as tmp:
        cache = json.loads(CACHE.read_text()) if args.cache and CACHE.exists() else {}
        todo = [(b, l) for b in args.only for l in langs]
        keys = {(b, l): cache_key(b, l, BENCHES[b][args.quick]) for b, l in todo if l != "Carla"} if args.cache else {}
        saved = {t: cache[k] for t, k in keys.items() if k in cache and len(cache[k]["times"]) >= args.runs}
        todo = [t for t in todo if t not in saved]
        with ThreadPoolExecutor(max(1, len(os.sched_getaffinity(0)) // 2)) as pool:
            built = pool.map(lambda t: build(t[1], HERE / t[0] / f"main.{LANGS[t[1]][0]}", Path(tmp) / t[0] / t[1]), todo)
            exes = dict(zip(todo, built))
        medians = {l: [] for l in langs}
        os.sched_setaffinity(0, {max(os.sched_getaffinity(0))})

        print("| Benchmark | " + " | ".join(langs) + " |\n| --- |" + " ---: |" * len(langs))
        for b in args.only:
            n = BENCHES[b][args.quick]
            times, outputs = {l: [] for l in langs}, set()
            for l in langs:
                if (b, l) in saved:
                    times[l] = saved[b, l]["times"]
                    outputs.add(saved[b, l]["output"].encode())
            fresh = [l for l in langs if (b, l) not in saved]
            for i in range(args.runs + 1):
                for l in fresh:  # interleaved, so a slow moment hits every language
                    t, out = run(exes[b, l], n)
                    outputs.add(out)
                    if i:  # the first round is a warm-up
                        times[l].append(t)
            if len(outputs) != 1:
                sys.exit(f"{b}: the languages disagree: {outputs}")
            for l in fresh:
                if (b, l) in keys:
                    cache[keys[b, l]] = {"times": times[l], "output": next(iter(outputs)).decode(), "size": exes[b, l].stat().st_size}
            if keys:
                CACHE.parent.mkdir(parents=True, exist_ok=True)
                CACHE.write_text(json.dumps(cache))
            for l in langs:
                medians[l].append(statistics.median(times[l]))
            cells = [f"{statistics.median(times[l]) * 1000:.0f} ms" for l in langs]
            print(f"| `{b}` (n = {n:,}) | " + " | ".join(cells) + " |", flush=True)
            spread = ", ".join(f"{l} {min(times[l])*1000:.0f}-{max(times[l])*1000:.0f}" for l in langs)
            print(f"{b}: result {outputs.pop().decode()}; min-max ms: {spread}", file=sys.stderr)
        # how much time each language takes for every second of the first one
        mean = [math.exp(statistics.fmean(math.log(t / u) for t, u in zip(medians[l], medians[langs[0]]))) for l in langs]
        print(f"| Geometric mean ({langs[0]} = 1) | " + " | ".join(f"{m:.2f}" for m in mean) + " |")
        first = args.only[0]
        kib = [f"{(saved[first, l]["size"] if (first, l) in saved else exes[first, l].stat().st_size) / 1024:,.0f} KiB" for l in langs]
        print(f"| Binary size (`{first}`) | " + " | ".join(kib) + " |")
        if saved:
            print(f"{len(saved)} results came from {CACHE}", file=sys.stderr)


if __name__ == "__main__":
    main()
