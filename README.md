<img align="right" src="./assets/icon.png" alt="Carla Logo" width="120px" height="120px">
<br><br>

# Carla

**Carla** is a multi-paradigm systems programming language. It gives you direct control over memory, system calls and data layout, with an explicit syntax and a small set of abstractions: tuples, extensions, concepts and compile-time type reflection. It has its own backend: there is no LLVM to install, no libc to link and no runtime to start.

```carla
..@import("json");

using Person = |c_strz `json:"name"`, byte `json:"age"`|;

extend Person {
    Person make = fn(c_strz name, byte age) { name, age }
    heap_string to_json = fn(self) { return @json(self); }
}

-- in main
let p := Person.make("Lucas", 14 as byte);
let text := p.to_json();
defer text.deinit();
io.println(text);
```

```text
{"name":"Lucas","age":14}
```

**[Documentation](https://carla-lang.vercel.app)** · [Getting started](#getting-started) · [The language](#the-language) · [The ecosystem](#the-ecosystem) · [The compiler](#the-compiler) · [Benchmarks](#benchmarks)

> [!WARNING]
> **Carla is in alpha.** Expect breaking changes between versions, `TODO`s in the code and some debug messages in **Portuguese**. The documentation has a list of the known limitations.

## Getting started

Download Carla from **[carla-lang.vercel.app/downloads](https://carla-lang.vercel.app/downloads)**, or build the whole toolchain from source with [`install.sh`](./install.sh), which installs it under `~/.carla`.

```sh
mkdir hello && cd hello
carla init      # creates src/main.crl, target.eva, Sake and core/constexpr.lua
carla build     # the result goes to target/
```

A complete program:

```carla
const io := @import("stdio");

@_start
int main = fn() {
    let language := "Carla";
    io.printf("Hello, World in %!\n", language);
    0
}
```

```text
Hello, World in Carla!
```

> [!NOTE]
> The other examples leave out `..@import("basic");`, `const io := @import("stdio");` and the `main` function. Lines after `-- in main` go inside `main`.

## The language

This is a taste of it. The [documentation](https://carla-lang.vercel.app) covers every feature, with examples that run.

### Functions and control flow

The last expression of a block, without `;`, is its value. There are no implicit conversions, a condition is always a `bool`, and the cases of a `switch` never fall through.

```carla
|int, c_strz| parse = fn(int code) {
    if code < 0 { return 0, "negative code"; }
    code * 2, nullptr
}

c_strz describe = fn(int status) {
    switch status {
        case 200: "ok"
        case 301, 302: "redirect"
        case let code where code >= 500: "server error"
        default: "unknown"
    }
}

-- in main
if let value, err := parse(21); err == nullptr { io.printf("%\n", value); }
if let _, err := parse(-1); err != nullptr { io.println(err); }
for let i : 0..3 { io.printf("% ", i); }
io.println(describe(503));
```

```text
42
negative code
0 1 2 server error
```

### Data and behavior

Data is a tuple, with a layout that you can predict. `extend` adds functions to any type, without a vtable or a hidden field, and `%:#` prints any value.

```carla
using Point = |int `id:"x"`, int `id:"y"`|;

extend Point {
    Point make = fn(int x, y) { x, y }
    void move = fn(self, int dx) { self->0.* += dx; }
}

extend int { int twice = fn(self) { self.* * 2 } }

-- in main
let p := Point.make(3, 4);
p.move(10);
io.printf("%:#\n", p);
io.printf("%\n", 21::twice());
```

```text
Point {
    x: 13,
    y: 4
}
42
```

### Concepts

A concept says what a type must be able to do, and it is checked where the function is called.

```carla
concept Scalable = T where (int) T.twice;

extend int   { int twice = fn(self) { self.* * 2 } }
extend int32 { int twice = fn(self) { .(self.* as int) * 2 } }

int four_times = fn<T>(T: Scalable v) { v.twice() * 2 }

-- in main
let a := 10;
let b := 20 as int32;
io.printf("% %\n", four_times(a), four_times(b));
```

```text
40 80
```

### Compile time

The precompiler repeats code, `constexpr` picks a block for each target, and the builtins turn what the compiler knows about a type into plain values.

```carla
@for |name, value| in (|red, 1|, |green, 2|, |blue, 4|) { const $name := $value; }

using Person = |int `id:"id"`, byte `id:"age"`|;

c_strz platform = fn() {
    constexpr(runa: os == Linux) { return "linux"; }
    constexpr(runa: os == Windows) { return "windows"; }
    "other"
}

-- in main
io.printf("% on %\n", red | blue, platform());
io.printf("% bytes, % members, age at %\n", @sizeof(Person), @fieldcount(Person), @offsetof(Person, 1));
```

```text
5 on linux
16 bytes, 2 members, age at 8
```

### Close to the machine

System calls, registers and function addresses are part of the language.

```carla
void hello = fn() { io.println("called through an address"); }
void run = fn(fn_ref callback) { fn callback(); }

-- in main
syscall! 0x1(1, "straight from the kernel\n", 25);     -- Linux x86_64 `write`
run(::hello);
```

```text
straight from the kernel
called through an address
```

### Principles

- **Explicit and predictable.** No implicit conversions, and no hidden allocations in the core language.
- **A keyword has one meaning**, whatever the context.
- **Tuples instead of structs.** One mechanism for grouping data, with a visible layout.
- **No runtime global variables.** Only compile-time constants are global.
- **A small core.** The standard library is closer to C's than to a large runtime's.
- **Embeddable.** Carla adapts to the host system, not the other way around.

## The ecosystem

Carla is made of small projects. Each one does one thing and can be used without the others.

| Project | What it is |
| --- | --- |
| **Carla** | The language and its compiler (this repository) |
| [**Morgana**](https://github.com/devlucasfs/morgana) | The backend: from an intermediate language to machine code |
| [**Norn**](https://github.com/devlucasfs/norn) | The precompiler: `@define`, `@match`, `@for`, `@if` |
| [**Runa**](https://github.com/devlucasfs/runa) | The compile-time environment, based on Lua, behind `constexpr` |
| [**Eva**](https://github.com/carla-repos/eva) | The configuration language of `target.eva` |
| [**Samar**](https://github.com/devlucasfs/samar) | The build language of the `Sake` file, which calls assemblers and linkers |

### A project

```text
workspace/
├── src/main.crl          entry file
├── core/constexpr.lua    compile-time definitions
├── target.eva            entry file, targets, precompiler
├── Sake                  build operations
└── target/               generated files
```

| Command | Description |
| --- | --- |
| `carla init` | Makes the current folder a Carla project |
| `carla build` | Compiles it |
| `carla upload` | Flashes the program to a microcontroller |
| `carla pkg` | Installs (`-i author@lib`) or updates (`-u author@lib`) packages, which are Git repositories |
| `carla lsp` | Starts the language server, for the editors |
| `carla version`, `carla help` | Version, and every command with its flags |

The standard library is plain Carla, in `~/.carla/libs`: text, input and output, memory, errors, JSON, floating point and wide numbers.

### Editors

`carla lsp` is a language server that works with the parser and the types of the compiler itself: errors while you type, completion, hover, signatures, definitions, references, the types of the variables and a formatter.

For [Zed](https://zed.dev), the extension [carla-zed](https://github.com/devlucasfs/carla-zed) has it together with the colors of Carla, Eva and Sake. Any other editor with LSP can start `carla lsp` by itself.

## The compiler

The compiler is written in Rust, in this repository. A file goes through these steps:

```text
 .crl ─► Norn ─► parser, types and constexpr ─► Morgana ─► Samar ─► binary
        macros      Carla           Runa       assembly    as, ld
```

| Where | What |
| --- | --- |
| [`src/compiler`](./src/compiler) | Parser, types and code generation; [`patterns`](./src/compiler/patterns) has one file for each form of the language, and [`builtin`](./src/compiler/builtin) one for each `@builtin` |
| [`src/lsp`](./src/lsp) | The language server and the formatter |
| [`src/commands`](./src/commands) | The commands of `carla` |
| [`default`](./default) | The files of a new project |
| [`benchmarks`](./benchmarks) | The programs of the table below |

It compiles to Linux, Windows, macOS and Android, on x86_64 and ARM64, to AVR and to the ESP32, and through an optional LLVM backend to RISC-V, STM32 and any Cortex-M. The targets are defined by Morgana, and the documentation has the list with what each one needs.

## Benchmarks

The same 27 algorithms written the same way in each language, single-threaded. The time is the geometric mean, with Carla as 1; lower is better.

| | Carla | Go | Rust | Zig |
| --- | ---: | ---: | ---: | ---: |
| **Time** | **1.00** | 1.26 | 1.04 | 1.07 |
| **Binary size** (`fib`, default build) | **14 KiB** | 2,496 KiB | 4,247 KiB | 3,754 KiB |

Counting a difference of up to 5% as a tie:

| Carla against | Faster | Level | Slower |
| --- | ---: | ---: | ---: |
| Go | 15 | 12 | 0 |
| Rust | 8 | 16 | 3 |
| Zig | 5 | 19 | 3 |

<details>
<summary>Every program, in milliseconds</summary>

| Benchmark | Carla | Go | Rust | Zig |
| --- | ---: | ---: | ---: | ---: |
| `fib` | **301** | 461 | 284 | 285 |
| `ackermann` | **110** | 269 | 110 | 160 |
| `tak` | **664** | 897 | 819 | 954 |
| `nqueens` | **177** | 188 | 175 | 168 |
| `collatz` | **216** | 496 | 274 | 214 |
| `gcd` | **165** | 166 | 166 | 165 |
| `primes` | **414** | 417 | 415 | 414 |
| `modpow` | **70** | 68 | 69 | 69 |
| `fnv` | **300** | 302 | 299 | 299 |
| `crc32` | **402** | 404 | 401 | 405 |
| `strsearch` | **183** | 228 | 176 | 179 |
| `life` | **396** | 575 | 416 | 419 |
| `insertion` | **153** | 216 | 157 | 157 |
| `quicksort` | **315** | 333 | 323 | 305 |
| `heapsort` | **384** | 424 | 428 | 399 |
| `bsearch` | **471** | 585 | 591 | 470 |
| `sieve` | **460** | 469 | 465 | 461 |
| `sum` | **65** | 260 | 65 | 257 |
| `matmul` | **38** | 56 | 48 | 38 |
| `floyd` | **64** | 95 | 84 | 65 |
| `knapsack` | **211** | 219 | 194 | 224 |
| `lcs` | **390** | 395 | 416 | 383 |
| `nbody` | **85** | 86 | 78 | 57 |
| `mandelbrot` | **135** | 134 | 138 | 138 |
| `spectral` | **111** | 112 | 111 | 110 |
| `chase` | **581** | 590 | 564 | 579 |
| `hashtable` | **434** | 456 | 430 | 440 |

</details>

- **Machine:** AMD Ryzen 5 4600G, Linux x86_64, `powersave` governor, each program pinned to one core; the median of 10 runs of the whole process.
- **Compilers:** this repository's Carla, Go 1.27.5, Rust 1.96.0 (`-C opt-level=3`), Zig 0.17.1 (`-O ReleaseFast`).
- **Input:** `n` is read at run time, so no compiler can solve the problem while building. Every run checks that all languages print the same result.
- The other binaries include debug information and symbols that can be stripped.

These are small programs, not whole applications. To repeat the measurements:

```sh
python3 benchmarks/run.py                       # everything, about 7 minutes
python3 benchmarks/run.py --only fib quicksort  # just some of them
```

## License

See [LICENSE](./LICENSE).
