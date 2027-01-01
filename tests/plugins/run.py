#!/usr/bin/env python3
"""Tests of `carla plugins` and `carla run`, with the compiler of $CARLA (or `carla`).

The home is another one, with the libraries of the real one: nothing that is installed changes."""
import os, pathlib, re, shutil, subprocess, sys, tempfile

CARLA = shutil.which(os.environ.get("CARLA", "carla")) or sys.exit("there is no carla")
REAL, failed = pathlib.Path.home() / ".carla", 0
top = pathlib.Path(tempfile.mkdtemp(prefix="carla-plugins-")); home, work = top / "home", top / "work"
(home / ".carla").mkdir(parents=True); work.mkdir()
for name in ("bin", "libs", "Basic"): (home / ".carla" / name).symlink_to((REAL / name).resolve())
ENV = {**os.environ, "HOME": str(home), "GIT_CONFIG_GLOBAL": str(top / "gitconfig"), "LD_LIBRARY_PATH": os.environ.get("LD_LIBRARY_PATH") or str(REAL / "bin")}
PLUGINS = home / ".carla/plugins"


def carla(*args, cwd=work, **more):
    r = subprocess.run([CARLA, *map(str, args)], cwd=cwd, env={**ENV, **more}, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60)
    return r.returncode, re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", r.stdout + r.stderr)


def check(name, ok, more=""):
    global failed
    failed += not ok
    print("ok  " if ok else "FAIL", name, "" if ok else f"\n{more}")


def made(name, code=None, change=None):
    carla("plugins", "-n", name); p = work / name / "src/main.crl"
    if code is not None: p.write_text(code)
    if change: p.write_text(change(p.read_text()))
    return work / name


def config(name, more=""): return '!!CONFIG { author: "ana", version: "2", %s reason: "r", name: "%s" }\n' % (more, name)


def simple(name, body, setup="", more=""):
    return HEAD + config(name, more) + "int start = fn(plugin carla) {\n" + body + "\n}\nvoid setup = fn(plugin carla) {\n    let c := carla.add_command(\"" + name + "\", \"about it\", ::start);\n    _ = c;\n" + setup + "\n}\nPLUGIN(setup)\n"


HEAD = '..@import("plugin");\n..@import("stdio");\n'
try:
    made("hello"); code, out = carla("plugins", "-i", "./hello"); check("a new one compiles and is installed", code == 0, out)
    check("without a warning", "WARN" not in out, out)
    code, out = carla("hello", "ana", "-lt2"); check("its command runs", code == 0 and out.strip() == "HELLO, ana!!!\nHELLO, ana!!!", out)
    check("what nobody wrote has its value", carla("hello")[1].strip() == "hello, world!")
    for args, want in ((["--tims", "3"], "Is it `--times`?"), (["-t", "11"], "from 1 to 10"), (["a", "b"], "nobody asked for `b`")): code, out = carla("hello", *args); check(f"  {' '.join(args)}: {want}", code == 14 and want in out, out)
    for args in (["hello", "--help"], ["hello", "a", "-h"], ["help", "hello"]): code, out = carla(*args); check(f"`{' '.join(args)}` is made by carla", code == 0 and all(w in out for w in ("hello 1.0", "Your name", "(MIT)", "carla hello [who] [flags]", "--times <1-10>", "How many times", "--quick", "carla hello ana --times 3")), out)
    code, out = carla("help"); check("help shows it, and who made it", "Says hello" in out and "Your name" in out and "What it is for" in out and "--quick" in out, out)
    check("the list shows it", "carla hello" in carla("plugins")[1])

    made("all", simple("all", r'''
    printf("% % [%] [%] %\n", carla.command(), carla.args(), carla.arg(0, "-"), carla.arg(9, "none"), carla.has("on"));
    printf("port % % %\n", carla.number("port"), carla.flag("name"), carla.flag("port2", "no"));
    if let text, code := carla.output("git", "--version"); true { printf("% %", code, text); }
    if let text, code := carla.output("no-such-program", "x"); true { printf("% [%]\n", code, text); }
    printf("% % %\n", carla.run("sh", "-c", "exit 3"), carla.run("no-such-program"), carla.start("no-such-program"));
    let slow := carla.start("sleep", "60"); printf("% ", carla.is_running(slow)); carla.stop(slow); printf("% ", carla.is_running(slow));
    let fast := carla.start("sh", "-c", "exit 4"); printf("% %\n", carla.wait(fast), carla.wait(fast));
    printf("% % %\n", carla.variable("MINE"), carla.variable("NOT_THERE") == nil, carla.setting("target", "main"));
    printf("% % %\n", carla.machine(), carla.version(), carla.project_folder());
    let before := carla.mark("."); _ = carla.run("sh", "-c", "echo x > here.txt"); printf("%\n", before != carla.mark("."));
    _ = carla.start("sleep", "61.5");
    let all := config(); let about := &all; @destruct(about);
    printf("% % % %\n", name, version, license == nil, site);
    42''', '''
    c.add_flag("port", "p", "a")::number(1, 100); c.add_flag("port2", "", "b")::takes("<x>"); carla.add_flag("name", "N", "c")::needed(); c.add_flag("on", "o", "d");''', 'site: "here",')); code, out = carla("plugins", "-i", "./all"); check("one that uses all of it compiles", code == 0, out)
    code, out = carla("all", "first", "--port=80", "--name", "ana", "-o", cwd=work / "all", MINE="yes")
    for want in ("all 1 [first] [none] 1", "port 80 ana no", "0 git version", "127 []", "3 127 0", "1 0 4 127", "yes 1 src/main.crl", str(work / "all")):
        check(f"  {want}", want in out, out)
    check("  a change of a file is seen", out.splitlines()[-2] == "1", out)
    check("  config() is the whole tuple, in any order, and nil for the rest", out.splitlines()[-1] == "all 2 1 here", out)
    check("  a flag that is needed", "`--name <value>` is missing" in carla("all", "x")[1])
    check("  the code of the end", code == 42, code)
    check("  what it started ends with it", subprocess.run(["pgrep", "-f", "sleep 61.5"], capture_output=True).returncode == 1)

    # what is wrong is said, and leaves what there was
    def refused(name, folder, want):
        code, out = carla("plugins", "-y", "-i", folder); check(name, code != 0 and want in out, out)
    refused("a command of Carla can't be taken", made("bad1", simple("bad1", "0", 'carla.add_command("build", "x", ::start);')), "`carla build` is already a command of Carla")
    refused("nor the one of another plugin", made("bad2", simple("bad2", "0", 'carla.add_command("hello", "x", ::start);')), "already of the plugin `hello`")
    refused("nor its trick", made("bad7", simple("bad7", "0", 'carla.add_trick("quick", "x", ::start);')), "`--quick` is already of the plugin `hello`")
    refused("nor a flag of Carla, as a trick", made("bad8", simple("bad8", "0", 'carla.add_trick("target", "x", ::start);')), "`--target` is already of Carla")
    refused("nor a name that is a path", made("bad3", simple("bad3", "0").replace('name: "bad3"', 'name: "../../x"')), "has to be of small letters")
    refused("without an author", made("bad9", simple("bad9", "0").replace('author: "ana",', "")), "needs `author`")
    refused("without the CONFIG", made("bad10", simple("bad10", "0").replace(config("bad10"), "")), "!!CONFIG")
    refused("with a field that isn't there", made("bad11", simple("bad11", "0", more='autor: "x",')), "didn't compile")
    refused("two flags with the same letter", made("bad12", simple("bad12", "0", 'c.add_flag("aa", "a", "x"); carla.add_flag("ab", "a", "x");')), "the letter of another flag")
    refused("one for a newer Carla", made("bad13", simple("bad13", "0", more='needs: "99.1",')), "needs Carla 99.1")
    refused("one that does nothing", made("bad14", HEAD + config("bad14") + "void setup = fn(plugin carla) { }\nPLUGIN(setup)\n"), "no `add_command`")
    refused("a library that isn't a plugin", made("bad4", "export int other = fn() { 1 }\n"), "isn't a plugin")
    refused("one of the future", made("bad5", 'export int carla_plugin_api = fn() { 99 }\n'), "update the compiler")
    refused("one that doesn't compile", made("bad6", "nope"), "didn't compile")
    refused("a folder without one", work, "target.eva")
    refused("a repository that is an option of git", "--upload-pack=x@y", "author@repository")
    # many commands, and the help of all of them
    made("many", simple("first", "0", 'carla.add_command("second", "the other", ::start); carla.add_flag("both", "b", "in the two");').replace('name: "first"', 'name: "many"'))
    check("one with many commands", carla("plugins", "-i", "./many")[0] == 0 and carla("second", "-b")[0] == 0)
    for args in (["many"], ["many", "--help"], ["help", "many"]): code, out = carla(*args); check(f"`{' '.join(args)}` shows all of them", code == 0 and "carla first" in out and "carla second" in out and out.count("--both") == 2, out)
    check("and each one has its own", "carla first" not in carla("second", "--help")[1]); carla("plugins", "-r", "many")

    # tricks, in the commands of Carla and in the ones of plugins
    made("tricks", HEAD + config("tricks") + r'''
int web = fn(plugin carla) { printf("before %: % %\n", carla.command(), carla.set_flag("target", "wasm64-web"), carla.set_flag("nothing", "x")); 0 }
int color = fn(plugin carla) { printf("color % [%]\n", carla.value(), carla.flag("target", "none")); 0 }
int stop = fn(plugin carla) { 9 }
void setup = fn(plugin carla) {
    carla.add_trick("for-web", "In the browser", ::web);
    carla.add_trick("color", "A color", ::color)::one_of("red", "green")::needed();
    carla.add_trick("stop-here", "No", ::stop);
}
PLUGIN(setup)
'''); code, out = carla("plugins", "-i", "./tricks"); check("one with only tricks", code == 0 and "--color:<red|green>" in out, out)
    (work / "p").mkdir(); carla("init", cwd=work / "p"); code, out = carla("build", "--for-web", cwd=work / "p")
    check("a trick changes a command of Carla", code == 0 and "before build: 1 0" in out and (work / "p/target/wasm64-web").is_dir(), out)
    code, out = carla("version", "--for-web", "--color:red"); check("one that isn't about the command", code == 0 and "before version: 0 0" in out and "color red [none]" in out, out)
    code, out = carla("version", "--color:blue"); check("its value has rules too", code == 14 and "one of red, green" in out, out)
    check("one without its value", "needs a value" in carla("version", "--color")[1])
    code, out = carla("version", "--stop-here"); check("a trick can stop it", code == 9 and "carla version" not in out, out)
    code, out = carla("hello", "ana", "--color=green"); check("in a command of a plugin", code == 0 and "color green" in out and "hello, ana!" in out, out)
    code, out = carla("hello", "--", "--color=green"); check("after a `--` it isn't a trick", "hello, --color=green!" in out, out)
    check("help shows them", "--for-web" in carla("help")[1]); carla("plugins", "-r", "tricks")

    (work / "hello/src/main.crl").write_text("nope"); code, out = carla("plugins", "-u", "hello")
    check("an update that fails keeps the old one", code != 0 and "hello, bia!" in carla("hello", "bia")[1], out)
    check("and leaves nothing behind", sorted(p.name for p in PLUGINS.iterdir()) == ["all", "hello"], list(PLUGINS.iterdir()))
    for wrong in ("../..", ".", "", "nothing"): check(f"`--remove '{wrong}'` removes nothing", carla("plugins", "-r", wrong)[0] != 0 and (PLUGINS / "hello").is_dir() and work.is_dir())
    check("remove", carla("plugins", "-r", "hello")[0] == 0 and carla("hello")[0] == 14 and not (PLUGINS / "hello").exists())
    (PLUGINS / "broken").mkdir(); code, out = carla("plugins"); check("a broken one doesn't stop the others", code == 0 and "carla all" in out and "broken" in out, out); (PLUGINS / "broken").rmdir()

    # from a repository: git goes to a folder instead of GitHub
    repo = top / "remote/ana/far.git"; repo.parent.mkdir(parents=True); made("far")
    code, out = carla("plugins", "--pack", cwd=work / "far"); binaries = list((work / "far/lib-binaries").glob("*/plugin.*")); check("pack", code == 0 and len(binaries) == 1, out)
    (work / "far/src/main.crl").write_text("nope, it isn't compiled")
    for args in (["init", "-q", "-b", "main"], ["add", "."], ["-c", "user.name=a", "-c", "user.email=a@a", "commit", "-qm", "x"]): subprocess.run(["git", *args], cwd=work / "far", env=ENV, check=True)
    shutil.copytree(work / "far", repo); (top / "gitconfig").write_text(f'[url "{top}/remote/"]\n\tinsteadOf = https://github.com/\n[safe]\n\tdirectory = *\n')
    code, out = carla("plugins", "-i", "ana@far"); check("without a terminal, nobody agrees with a remote one", code != 0 and "--yes" in out and not (PLUGINS / "far").exists(), out)
    code, out = carla("plugins", "-i", "ana@far", "--yes"); check("from a repository, without compiling", code == 0 and "hello, x!" in carla("far", "x")[1], out)
    check("and again, from the same place", carla("plugins", "-u", "far")[0] == 0)
finally:
    shutil.rmtree(top, ignore_errors=True)
print("failed:", failed); sys.exit(failed > 0)
