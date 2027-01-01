#!/usr/bin/env python3
"""What a program of Linux x86_64 has with the outside, with the compiler of $CARLA (or `carla`): numbers of 128 and 256 bits in
functions of C (it needs gcc), the words of the command, float16 with and without F16C, and a folder with a space, a quote and a $."""
import os, pathlib, shutil, subprocess, sys, tempfile

CARLA = shutil.which(os.environ.get("CARLA", "carla")) or sys.exit("there is no carla")
ENV = {**os.environ, "LD_LIBRARY_PATH": os.environ.get("LD_LIBRARY_PATH") or str(pathlib.Path.home() / ".carla/bin")}
top = pathlib.Path(tempfile.mkdtemp(prefix="carla-outside-")); failed = 0
HEAD = '..@import("basic");\nconst io := @import("stdio");\n'

C = """#include <stdio.h>
typedef __int128 i; typedef unsigned _BitInt(256) b;
void show(i a, int n, i c) { printf("%lx %lx %d %lx %lx\\n", (long) (a >> 64), (long) a, n, (long) (c >> 64), (long) c); fflush(stdout); }
void mixed(int z, int y, int x, int w, int v, i a, int k) { printf("%d %lx %lx %d\\n", v, (long) (a >> 64), (long) a, k); fflush(stdout); }
i twice(i a) { return a * 2; }
void big(b a, int n) { printf("%lx %lx %d\\n", (long) (a >> 192), (long) a, n); fflush(stdout); }
b next(b a) { return a + 1; }
"""
ABI = HEAD + """extern void show = fn(int128 a, int32 n, int128 c);
extern void mixed = fn(int32 z, int32 y, int32 x, int32 w, int32 v, int128 a, int32 k);
extern int128 twice = fn(int128 a);
extern void big = fn(uint256 a, int32 n);
extern uint256 next = fn(uint256 a);
@_start
int main = fn() {
    let a := 0x0123456789ABCDEF as int128 << 64 | 7 as int128;
    show(a, 5, a + 1 as int128);
    mixed(1, 2, 3, 4, 5, a, 9);
    show(twice(a), 1, -1 as int128);
    let b := 0xAB as uint256 << 192 | 9 as uint256;
    big(next(b), 4);
    0
}
"""
WORDS = HEAD + """..@import("args");
@_start
int main = fn() {
    let w := program_args();
    for int i = 1; i < w.len(); i++ { io.printf("[%]", w.at(i)); }
    io.printf(" % % [%]\\n", w.has("-v"), w.has("-"), w.at(99));
    w.deinit();
    0
}
"""
HALF = HEAD + """@_start
int main = fn() {
    let sum := 7 as uint64;
    for int i = 0; i < 65536; i++ {
        let bits := i as uint16; let p := &bits as float16*;
        let f := p.* as float32; let b := .(&f as uint32*).* + .(i * 7) as uint32; let g := .(&b as float32*).*;
        let x := g as float16; let y := .(g as float64) as float16; let z := p.* + p.*;
        @for v in (x, y, z) { sum = .(sum ^ .(&$v as uint16*).* as uint64) * 1099511628211 as uint64; }
    }
    io.printf("%\\n", sum);
    0
}
"""


def run(name, code, *args, flags=(), library=None):
    where = top / name; where.mkdir(exist_ok=True)
    subprocess.run([CARLA, "init"], cwd=where, env=ENV, stdout=subprocess.DEVNULL)
    (where / "src/main.crl").write_text(code)
    if library:
        (where / "libs").mkdir(exist_ok=True); (where / "w.c").write_text(library)
        subprocess.run(["gcc", "-O1", "-shared", "-fPIC", "w.c", "-o", "libs/libw.so"], cwd=where, check=True); flags = [*flags, "-l", "shared:w"]
    built = subprocess.run([CARLA, "build", "-N", "-t", "auto", *flags], cwd=where, env=ENV, capture_output=True, text=True)
    if built.returncode: return built.stdout + built.stderr
    return subprocess.run([where / "target/x86_64-linux/native-bin/bin", *args], capture_output=True, text=True).stdout


def check(name, got, want):
    global failed
    failed += got != want
    print("ok  " if got == want else "FAIL", name, "" if got == want else f"\n{got!r}\n{want!r}")


check("wide numbers in C", run("abi", ABI, library=C), "123456789abcdef 7 5 123456789abcdef 8\n5 123456789abcdef 7 9\n2468acf13579bde e 1 ffffffffffffffff ffffffffffffffff\nab a 4\n")
check("the words of the command", run("words", WORDS, "a b", "-v", "", "x"), "[a b][-v][][x] 1 0 []\n")
check("a strange folder", run("a b's $x", WORDS, "-"), "[-] 0 1 []\n")
check("float16 in an old processor", run("old", HALF, flags=["--cpu", "baseline"]), run("new", HALF))
shutil.rmtree(top)
print("failed:", failed)
sys.exit(failed > 0)
