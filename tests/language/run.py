#!/usr/bin/env python3
"""Small programs, one for each rule of the language, with the compiler of $CARLA (or `carla`): `run.py [part of a name...]`.

The first lines of each file of `cases` say what has to happen: `-- out:` is all that it prints, `-- warning:` is a part of a
warning of the build, and `-- error:` is a part of the error, in a program that isn't built."""
import concurrent.futures, json, os, pathlib, re, shutil, subprocess, sys, tempfile

CARLA = shutil.which(os.environ.get("CARLA", "carla")) or sys.exit("there is no carla")
CASES = pathlib.Path(__file__).parent / "cases"
ENV = {**os.environ, "LD_LIBRARY_PATH": os.environ.get("LD_LIBRARY_PATH") or str(pathlib.Path.home() / ".carla/bin")}
top = pathlib.Path(tempfile.mkdtemp(prefix="carla-language-"))


def case(file):
    text = file.read_text()
    want = {k: json.loads(v) for k, v in re.findall(r"^-- (out|warning|error): (.*)$", text, re.M)}
    where = top / file.stem; where.mkdir()
    subprocess.run([CARLA, "init"], cwd=where, env=ENV, stdout=subprocess.DEVNULL)
    (where / "src/main.crl").write_text(text)
    built = subprocess.run([CARLA, "build", "-N", "-t", "x86_64-linux"], cwd=where, env=ENV, capture_output=True, text=True, timeout=60)
    said = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", built.stdout + built.stderr)
    if "error" in want: return file.stem, built.returncode != 0 and want["error"] in said, said
    if built.returncode: return file.stem, False, said
    ran = subprocess.run([where / "target/x86_64-linux/native-bin/bin"], capture_output=True, text=True, timeout=10)
    warned = want["warning"] in said if "warning" in want else "WARN" not in said
    return file.stem, ran.stdout == want["out"] and warned, f"{ran.stdout!r}, {ran.returncode}\n{said if not warned else ''}"


files = [f for f in sorted(CASES.glob("*.crl")) if not sys.argv[1:] or any(a in f.stem for a in sys.argv[1:])]
failed = 0
with concurrent.futures.ThreadPoolExecutor(6) as pool:
    for name, ok, more in pool.map(case, files):
        failed += not ok
        print("ok  " if ok else "FAIL", name, "" if ok else f"\n{more}")
shutil.rmtree(top)
print(f"{len(files)} programs, {failed} failed")
sys.exit(failed > 0)
