#!/usr/bin/env python3
"""Tests of `carla pkg`, with the compiler of $CARLA (or `carla`): what it changes in a project, and what it doesn't.

The packages come from a folder in the place of GitHub, and the home is another one."""
import os, pathlib, shutil, subprocess, sys, tempfile

CARLA = shutil.which(os.environ.get("CARLA", "carla")) or sys.exit("there is no carla")
REAL, failed = pathlib.Path.home() / ".carla", 0
top = pathlib.Path(tempfile.mkdtemp(prefix="carla-pkg-")); home = top / "home"
(home / ".carla/libs").mkdir(parents=True)
for name in ("bin", "Basic"): (home / ".carla" / name).symlink_to((REAL / name).resolve())
for name in (REAL / "libs").iterdir(): (home / ".carla/libs" / name.name).symlink_to(name.resolve())
(top / "gitconfig").write_text(f'[url "{top}/remote/"]\n\tinsteadOf = https://github.com/\n[safe]\n\tdirectory = *\n')
ENV = {**os.environ, "HOME": str(home), "GIT_CONFIG_GLOBAL": str(top / "gitconfig"), "LD_LIBRARY_PATH": os.environ.get("LD_LIBRARY_PATH") or str(REAL / "bin")}


def carla(where, *args):
    r = subprocess.run([CARLA, *args], cwd=where, env={**ENV, "PATH": f"{pathlib.Path(CARLA).resolve().parent}:{os.environ['PATH']}"}, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60)
    return r.returncode, r.stdout + r.stderr


def check(name, ok, more=""):
    global failed
    failed += not ok
    print("ok  " if ok else "FAIL", name, "" if ok else f"\n{more}")


def package(name, files):
    folder = top / f"remote/ana/{name}.git"
    for path, text in files.items(): (folder / path).parent.mkdir(parents=True, exist_ok=True); (folder / path).write_text(text)
    for args in (["init", "-q", "-b", "main"], ["add", "-A"], ["-c", "user.name=a", "-c", "user.email=a@a", "commit", "-qm", "x"]): subprocess.run(["git", *args], cwd=folder, env=ENV, check=True)
    return folder


def project(name):
    folder = top / name; folder.mkdir(); carla(folder, "init"); return folder


def both(p): return (p / "target.eva").read_text(), (p / "src/main.crl").read_text()


try:
    # a package that is compiled here, with a function that the program calls
    eva = (pathlib.Path(__file__).parents[2] / "default/target.eva").read_text().replace('[ "auto" ]', '[ { target: "auto", outputs: [ "shared-object" ] } ]')
    sake, lua = ((pathlib.Path(__file__).parents[2] / "default" / f).read_text() for f in ("Sake", "constexpr.lua"))
    six = package("six", {"target.eva": eva, "Sake": sake, "core/constexpr.lua": lua, "src/main.crl": "export int number_six = fn() { 6 }\n", "include.h.crl": "extern int number_six = fn();\n"})
    package("only", {"target.eva": eva, "Sake": sake, "core/constexpr.lua": lua, "src/main.crl": "export int x_only = fn() { 1 }\n", "include.h.crl": "int seven = fn() { 7 }\n"})

    a = project("a"); was = both(a); code, out = carla(a, "pkg", "-i", "ana@six"); now = both(a)
    check("installed", code == 0, out)
    check("the library is in target.eva, and the rest is the same", now[0] == was[0].replace('artifacts: [ "auto" ]', 'artifacts: [ "auto" ]\nlibs: "shared:six"'), now[0])
    check("the .crl is in the main file, and the rest is the same", now[1] == was[1].replace('@import("stdio");\n', '@import("stdio");\n..@import("./../libs/six.h.crl");\n'), now[1])
    code, out = carla(a, "build"); check("it compiles with nothing else to do", code == 0, out)
    (a / "src/main.crl").write_text(now[1].replace("    0\n", '    io.printf("%\\n", number_six());\n    0\n'))
    code, out = carla(a, "run", "-t", "auto"); check("and the library is called", out.rstrip().endswith("6"), out)

    mine = both(a); code, out = carla(a, "pkg", "-i", "ana@only"); now = both(a)
    check("a second one goes after the first", 'libs: "shared:six,shared:only"' in now[0] and now[1].index("six.h.crl") < now[1].index("only.h.crl") and carla(a, "build")[0] == 0, "\n".join(now) + out)

    (a / "target.eva").write_text(mine[0]); (a / "src/main.crl").write_text(mine[1].replace('..@import("./../libs/six.h.crl");\n', "").replace("number_six()", "1"))
    (six / "new").write_text("x"); subprocess.run("git add -A && git -c user.name=a -c user.email=a@a commit -qm y", shell=True, cwd=six, env=ENV); mine = both(a)
    code, out = carla(a, "pkg", "-u", "ana@six"); check("an update doesn't put back what the owner took out", code == 0 and both(a) == mine, out)

    b = project("b"); was = both(b); code, out = carla(b, "pkg", "-i", "ana@six", "--no-setup"); check("--no-setup changes nothing", code == 0 and both(b) == was and (b / "libs/libsix.so").exists(), out)
    c = project("c"); (c / "src/part.crl").write_text('const s := @import("./../libs/six.h.crl");\n'); was = both(c); carla(c, "pkg", "-i", "ana@six"); check("a file that already imports it is enough", both(c)[1] == was[1])
    d = project("d"); (d / "target.eva").write_text("@target\nmain: [\n"); code, out = carla(d, "pkg", "-i", "ana@six"); check("a target.eva with a mistake stays, and it says what to write", (d / "target.eva").read_text() == "@target\nmain: [\n" and 'shared:six' in out and "stays as it is" in out, out)
    e = project("e"); (e / "src/main.crl").unlink(); code, out = carla(e, "pkg", "-i", "ana@six"); check("without a main file it says it", code == 0 and "stays as it is" in out and not (e / "src/main.crl").exists(), out)
    f = top / "f"; f.mkdir(); code, out = carla(f, "pkg", "-i", "ana@six"); check("out of a project it only installs", code == 0 and sorted(p.name for p in f.iterdir()) == ["libs", "local-packages"], out)
    g = project("g"); code, out = carla(g, "pkg", "-g", "-i", "ana@six"); check("global", '..@import("six.h");' in both(g)[1] and carla(g, "build")[0] == 0, both(g)[1] + out)
finally:
    shutil.rmtree(top, ignore_errors=True)
print("failed:", failed); sys.exit(failed > 0)
