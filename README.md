<img align="right" src="./assets/icon.png" alt="Carla Logo" width="120px" height="120px">
<br><br>

# Carla

**Carla** is a compiled systems language with manual memory, an explicit layout for data, and its own backend. The same language builds for Linux, Windows, macOS, Android, the browser and microcontrollers with 2 KiB of RAM.

```carla
const io := @import("stdio");

@_start
int main = fn() {
    io.printf("Hello, World in %!\n", "Carla");
    0
}
```

**[Documentation](https://carla-lang.vercel.app)** · [Install](#install) · [Language](#language) · [Targets](#targets) · [Commands](#commands) · [Plugins](#plugins) · [Standard library](#standard-library) · [How it is made](#how-it-is-made)

> [!NOTE]
> **Carla 27.0, "The first stable release", is in stable-beta.** It left the alpha: it is ready to be used, and what is still missing is in the [known limitations](https://carla-lang.vercel.app/docs/carla/known-limitations).

## Install

```sh
bash <(curl -fsSL https://raw.githubusercontent.com/devlucasfs/carla/main/install.sh)
```

It compiles everything from source into `~/.carla`. For Windows, and for what is already compiled, see the [downloads](https://carla-lang.vercel.app/downloads).

```sh
mkdir hello && cd hello
carla init      # src/main.crl, target.eva, core/constexpr.lua and Sake
carla run
```

## Language

- **Explicit.** No implicit conversions, and no hidden allocations in the language.
- **Tuples instead of structs.** One way to group data, with a layout that you can see. `extend` gives functions to any type.
- **Errors are values.** No exceptions: a function that can fail returns more than one value.
- **No global variables at run time.** Only constants are global.
- **Generics by concepts**, macros over tokens (`@define`, `@match`, `@for`), and compile time in Lua (`constexpr`).

```carla
..@import("basic");
const io := @import("stdio");

using Point = |int `id:"x"`, int `id:"y"`|;             -- 16 bytes, and nothing else

extend Point {
    void move = fn(self, int dx) { @destruct(self); x += dx; }      -- `x` is the member itself
}

|int, bool| divide = fn(int a, int b) {
    if b == 0 { return 0, false; }
    a / b, true                                         -- the last expression is what it returns
}

concept Shape = T where (int) T.area();
using Square = |int|;
extend Shape for Square { int area = fn(self) { self->0.* * self->0.* } }
int twice_area = fn<T: Shape>(T shape) { shape.area() * 2 }

c_strz platform = fn() {
    constexpr(runa: os == Linux) { return "linux"; }    -- what isn't chosen isn't compiled
    "other"
}

@_start
int main = fn() {
    let p := Point { 3, 4 };
    p.move(10);
    if let half, ok := divide((&p)->0.*, 2); ok { io.printf("% % %\n", half, twice_area(Square { 3 }), platform()); }
    0
}
```

```text
6 18 linux
```

Of a pointer, `p->0` is the address of the first member and `p.*` is what is there. `defer` runs at the end of a block, and frees what was allocated in it. Inline assembly, system calls, atomics, threads, SIMD loops and registers with fields are in the [documentation](https://carla-lang.vercel.app).

## Targets

| Target                                              | Output                                                                                        |
| --------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| `auto`                                              | This machine, with all that its processor has (AVX2, BMI2...). It may not run in an older one |
| `x86_64-linux` `aarch64-linux` `aarch64-android`    | ELF, without a libc                                                                           |
| `x86_64-windows` `aarch64-windows` `aarch64-darwin` | PE and Mach-O                                                                                 |
| `wasm64-web`                                        | A page, with a WebAssembly backend that needs nothing else                                    |
| `avr_atmega328p` `xtensa_lx6` `xtensa_lx7`          | Arduino Uno, ESP32, ESP32-S3                                                                  |
| `llvm --larch:<machine>`                            | RISC-V, STM32, Cortex-M: optional, with LLVM                                                  |

`outputs` in `target.eva`, or `-o`, chooses between `native-bin`, `static-archive` and `shared-object`. The machine code is kept in `target/.cache`, by its contents: what didn't change is only linked again.

The same program blinks a LED in an Arduino, an ESP32 or an STM32:

```carla
..@import("hal");

@_start
int main = fn() {
    hal_start();
    let led := gpio.init(LED);
    led.output();
    while true { led.toggle(); delay_ms(500 as uint32); }
    0
}
```

```sh
carla build -t avr_atmega328p -M arduino && carla upload
```

`carla regs` makes typed registers from the SVD or the ATDF of a chip, and `carla upload` finds the board and the tool: [peripherals](https://carla-lang.vercel.app/docs/carla/peripherals), [upload](https://carla-lang.vercel.app/docs/carla/upload).

## Commands

| Command                    | What it does                                                                                                                                                                               |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `carla init`               | Makes the folder a project                                                                                                                                                                 |
| `carla build`              | Compiles. `-t` target, `-o` outputs, `-m` main file, `-l` libraries, `--cpu`, `--no-cache`                                                                                                 |
| `carla run`                | Builds and runs: here, in the browser, with `qemu` or `wine`, or in a board. It asks for the target in one of each 3 runs; `-t` doesn't ask, and what comes after `--` goes to the program |
| `carla pkg -i author@repo` | Installs a library, and puts it in the `target.eva` and in the main file of the project. `--no-setup` only installs                                                                        |
| `carla plugins`            | [Plugins](#plugins)                                                                                                                                                                        |
| `carla upload`             | Writes the program in a board                                                                                                                                                              |
| `carla regs`               | Registers of a chip, from the file of its maker                                                                                                                                            |
| `carla lsp`                | The language server                                                                                                                                                                        |
| `carla help`               | All of them, with their flags, and the plugins                                                                                                                                             |

The flags that you don't write come from `@target`, in [`target.eva`](./default/target.eva), that explains each field.

## Plugins

A plugin adds commands, flags and tricks to `carla`. It is a shared library written in Carla (`.so`, `.dll`), that `carla` opens in its own process, and only when one of its commands is called.

```sh
carla plugins                           # the ones that are installed
carla plugins -i author@repository      # from GitHub; -p for codeberg or bitbucket
carla plugins -i ./folder               # from this machine: it is compiled
carla plugins -u name                   # the same one again, as it is now
carla plugins -r name
```

> [!IMPORTANT]
> A plugin runs as you, without a sandbox. `carla` asks before it installs one from a repository.

[`hot-reload`](https://github.com/devlucasfs/carla-hot-reload) is a whole one: it shows an app of carla-ui while you write it, in a phone, in the browser or in a window.

### Write one

`carla plugins -n hello` makes a project that already works. All of it is one file:

```carla
..@import("plugin");
..@import("stdio");

!!CONFIG {
    name: "hello",
    reason: "Says hello",
    version: "1.0",
    author: "Ana",
}

int hello = fn(plugin carla) {
    for let i : 0..carla.number("times") { printf("hello, %!\n", carla.arg(0)); }
    0                                                                   -- the exit code
}

int quick = fn(plugin carla) { _ = carla.set_flag("cpu", "native"); 0 }

void setup = fn(plugin carla) {
    let command := carla.add_command("hello", "Says hello", ::hello);
    command.add_arg("who", "Who gets it")::otherwise("world");
    command.add_flag("times", "t", "How many times")::number(1, 10)::otherwise("1");

    carla.add_trick("quick", "Only for this processor", ::quick);       -- carla build --quick
}

PLUGIN(setup)
```

```text
$ carla hello ana -t 2
hello, ana!
hello, ana!
$ carla hello --tims 2
[Carla FAIL]: there is no flag `--tims`. Is it `--times`?
```

**`!!CONFIG`** says what it is. The fields go in any order, and become a function `config()` that always gives the same tuple, with nil in the ones that you didn't write.

| Field                              |                                                          |
| ---------------------------------- | -------------------------------------------------------- |
| `name` `reason` `version` `author` | Needed. The name has small letters, numbers, `-` and `_` |
| `license` `site` `contact` `notes` | Shown in the help                                        |
| `needs`                            | The oldest Carla where it works, as `"27.0"`     |

**`setup`** only says what there is. It also runs when the plugin is installed, and what it said is kept in `plugin.eva`: `carla help` and `carla plugins` read that file, and run nothing.

| In the `setup`                          |                                                                                                                                           |
| --------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `carla.add_command(name, about, ::f)`   | `carla name`. `f` is an `int f = fn(plugin carla)`                                                                                        |
| `command.add_flag(name, letter, about)` | `--name` and `-n`. In `carla`, and not in a command, it is of all of them                                                                 |
| `command.add_arg(name, about)`          | What comes without a `-`, in order                                                                                                        |
| `command.example(line)`                 | For the help                                                                                                                              |
| `carla.add_trick(name, about, ::f)`     | `--name` or `--name:value` in **any** command of `carla`. `f` runs before it, and can change its flags. Another number than 0 stops there |
| `carla.add_program(name, main, libs)`   | Another program of the plugin, compiled when it is installed                                                                              |

A flag without a rule is there or it isn't. With one of these, that go in a row, it has a value:

| Rule                                                     |                                       |
| -------------------------------------------------------- | ------------------------------------- |
| `::takes("<file>")`                                      | Any text, shown like that in the help |
| `::number(low, high)` `::one_of("a", "b")` `::is_file()` | Checked before the command runs       |
| `::needed()`                                             | The command doesn't run without it    |
| `::otherwise("x")`                                       | What it is when nobody writes it      |

From these, `carla` reads the command line, says what is wrong, and makes `carla hello --help`.

**In a command**, `carla` is the way to the rest:

|                                                                           |                                                           |
| ------------------------------------------------------------------------- | --------------------------------------------------------- |
| `arg(i)` `args()` `flag(name)` `number(name)` `has(name)`                 | What was written. nil when it isn't there                 |
| `value()` `command()` `set_flag(name, value)` `drop_flag(name)`           | For a trick: its value, and the command that comes after  |
| `run(...)` `start(...)` `stop(p)` `wait(p)` `is_running(p)` `output(...)` | Other programs. `"carla"` is this same compiler           |
| `ask(title, ...)` `sure(question)`                                        | A question, with the arrows. -1 when there is no terminal |
| `good` `warn` `bad` `note` `open(url)`                                    | A line in the terminal; the browser                       |
| `mark(folder)`                                                            | A number that changes when a file does                    |
| `setting(section, name)` `variable(name)`                                 | Of `target.eva`, and of the environment                   |
| `project_folder()` `own_folder()` `machine()` `version()`                 | Where it is                                               |

The texts that it gives last until the command ends, and only the first thread can call it.

### Publish one

Push the project to a repository. To spare who installs it from compiling, run `carla plugins --pack` in each system: it fills `lib-binaries/<machine>/`, that goes in the repository too. The folder `files`, if there is one, is installed with the plugin.

The library exports `carla_plugin_api`, `carla_plugin_config` and `carla_plugin_setup`. `carla` refuses the one of another version of that interface, and says which side to update.

## Standard library

[`carla-std`](https://github.com/carla-repos/carla-std) is written in Carla, and only what you import is compiled.

|                 |                                                               |
| --------------- | ------------------------------------------------------------- |
| Text            | `stdio` `strings` `text` `regex` `json`                       |
| Numbers         | `numbers` `math` `random` `linalg` `linalg_small`             |
| Data and memory | `containers` `algo` `concepts` `memory` `mem` `arena` `nashj` |
| System          | `files` `clock` `errors` `net/request` `net/dns`              |
| Threads         | `threads` `parallel` `parallel_math` `parallel_linalg`        |
| Boards          | `hal` `embedded`                                              |
| The compiler    | `plugin`                                                      |

## How it is made

A file goes through Norn (macros), the front of Carla (types, generics, `constexpr`), and Morgana (optimizer, registers, machine code). There is no LLVM in the way, unless you ask for its target.

| Project                                                                                                            |                                                                               |
| ------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------- |
| **Carla**                                                                                                          | The language and its commands, in Rust: this repository                       |
| [**Morgana**](https://github.com/devlucasfs/morgana)                                                               | The backend                                                                   |
| [**Norn**](https://github.com/devlucasfs/norn)                                                                     | The macros                                                                    |
| [**Runa**](https://github.com/devlucasfs/runa)                                                                     | Compile time, based on Lua                                                    |
| [**Eva**](https://github.com/carla-repos/eva)                                                                      | The language of `target.eva`                                                  |
| [**Samar**](https://github.com/devlucasfs/samar)                                                                   | The language of the `Sake`: how to assemble and link                          |
| [**carla-ui**](https://github.com/devlucasfs/carla-ui), [**carla-http**](https://github.com/devlucasfs/carla-http) | Apps for the desktop, the web and Android; HTTP/1.1, 2 and 3 (Also websocket) |
| [**carla-zed**](https://github.com/devlucasfs/carla-zed)                                                           | The extension for Zed. Other editors use `carla lsp`                          |

[`benchmarks`](./benchmarks) has 40 programs in Carla, Go, Rust and Zig. The tests are `tests/std/run.py`, `tests/stress/run.py`, `tests/pkg/run.py` and `tests/plugins/run.py`.

## License

See [LICENSE](./LICENSE).
