<img align="right" src="./assets/icon.png" alt="Carla Logo" width="120px" height="120px">
<br><br>

# Carla

**Carla** is a multi-paradigm systems programming language. It gives you direct control over memory, system calls and data layout, with an explicit syntax and a small set of abstractions: tuples, extensions, concepts, and compile-time type reflection. It has its own backend: there is no LLVM to install, no libc to link and no runtime to start. The same language goes from a PC with threads to an Arduino with 2 KiB of RAM.

```carla
..@import("json");

using Person = |c_strz `json:"name"`, byte `json:"age"`|;

extend Person {
    Person make = fn(c_strz name, byte age) { name, age }
    heap_string to_json = fn(self) { return @json(self); }
}

-- in main
let p := Person.make("Lucas", 17 as byte);
let text := p.to_json();
defer text.deinit();
io.println(text);
```

```text
{"name":"Lucas","age":17}
```

**[Documentation](https://carla-lang.vercel.app)** · [Getting started](#getting-started) · [The language](#the-language) · [The standard library](#the-standard-library) · [The ecosystem](#the-ecosystem) · [The compiler](#the-compiler) · [Benchmarks](#benchmarks)

> [!WARNING]
> **Carla is in alpha.** Expect breaking changes between versions, `TODO`s in the code and some debug messages in **Portuguese**. The documentation has a list of the known limitations.

## What's new in 26.7

- **Registers with typed bits:** `reg[8] { 1: double_speed, 5: ro can_send, 4..=5: parity Parity }`, whole peripherals with `reg { 0x0: status Status }`, and functions of their own with `extend`.
- **`carla regs`** writes them from the file that the manufacturer of the chip gives, SVD or ATDF.
- **`asm!`** puts instructions of the processor in a function, with your variables in its registers.
- **`enum`** for any place, and `.even` takes the type of where it goes.
- **Faster JSON and regular expressions,** with SIMD in x86_64 and ARM64: about 4 times on average in our tests.

### From 26.6

- **`if` is a value:** `let kind := if age >= 18 : "adult" else "minor";`, anywhere that an expression goes.
- **A result that nothing uses gives a warning,** and `_ = save(name);` ignores it on purpose.
- **A `var` can take a name that is in use,** also with another type, so every `err` can be called `err`. The `defer`s of the old one run at that moment, and there is a warning, that **`unsafe!`** turns off.
- **`let p := Person { 7, "Lucas" };`** builds a tuple without a group around it.

### From 26.5, The System Expansion

- **A standard library for real programs:** texts, regular expressions, mathematics, containers, files, allocators and [threads](#threads-and-atomics), on Linux, Windows, macOS and Android, without the C library.
- **Hardware:** [one HAL](#the-same-program-on-three-boards) for the Arduino Uno, the ESP32 and the STM32F103, and drivers that work with any other.
- **[Concepts](#concepts)** for values of every size, which name a type once (`fn<T: Shape>(T a, T* b)`), are combined with `+`, and are implemented with `extend Shape for Square`.
- **`atomic!`** with memory orders, **`volatile!`**, **`panic!`** and **`nopanic!`**.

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

An `if` with an `else` is also a value, anywhere: only the branch that is chosen runs. A call whose result nothing uses gets a warning, and `_ =` says that it's on purpose.

```carla
int save = fn(c_strz name) { io.printf("saved %\n", name); 0 }

-- in main
let age := 17;
let kind := if age >= 18 : "adult" else "minor";
io.printf("% %\n", kind, 100 + if age > 12 { let extra := age * 2; extra } else { 0 });
_ = save(kind);                     -- `save(kind);` gives a warning
```

```text
minor 134
saved minor
```

`if var` leaves the names of a tuple in the block, and the next one can take them again with another type. What a `defer` had for the old one is done at that moment. It gives a warning, that `unsafe!;` turns off for a file and `fn() unsafe! { }` for a function.

```carla
|int, c_strz| read_age = fn() { return 17, "no error"; }
|int, bool| read_year = fn() { return 2026, false; }

void show = fn() unsafe! {
    if var age, err := read_age(); false {}
    io.printf("% %\n", age, err);
    if var year, err := read_year(); false {}          -- `err` is a `bool` from here
    io.printf("% %\n", year, err);
}

-- in main
show();
```

```text
17 no error
2026 0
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

A concept says what a type must be able to do. A function gives a name to a type and says its concepts once, and they hold in all of it. `+` asks for more than one.

```carla
concept Shape = T where (int) T.area();
concept Named = T where (c_strz) T.name();
concept Order = T where (int) T.compare(T);

using Square = |int|;
using Box = |int, int|;

extend Shape for Square { int area = fn(self) { self->0.* * self->0.* } }
extend Shape + Named for Box {
    int area = fn(self) { self->0.* * self->1.* }
    c_strz name = fn(self) { "box" }
}
extend Order for int { int compare = fn(self, int other) { self.* - other } }

Square square_of = fn(int side) { return side,; }
Box box_of = fn(int w, h) { Box { w, h } }

T biggest = fn<T: Order>(T a, T* b, T c) {
    let best := a;
    if best.compare(b.*) < 0 { best = b.*; }
    if best.compare(c) < 0 { best = c; }
    best
}
int both = fn<A, B>(A: Shape a, B: Shape b) { a.area() + b.area() }
c_strz describe = fn<T: Shape + Named>(T* it) { it.*.name() }

-- in main
let n := 8;
let box := box_of(4, 5);
io.printf("%\n", biggest(3, &n, 5));
io.printf("% %\n", both(square_of(3), box), describe(&box));
```

```text
8
29 box
```

- **There is only one function,** whatever the types that call it are. It gets a hidden table with the size of `T` and the address of its methods, which the caller makes. That is why, inside of it, a `T` has the methods of its concepts and no operators.
- **`extend Shape for Square { }`** checks that all that `Shape` asks for is there, and nothing else. A plain `extend` with the same methods is also enough to be a `Shape`.
- **`concept Solid = Shape + Named;`** gives a name to a combination, `concept Any = T where _;` asks for nothing, and `concept Send = T;` is a mark: only a type with an `extend Send for Type {}` has it.
- **The address** `::f<T>` can be taken where `T` is also a parameter; the call through it gets `@vtable(T)` first.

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

| Word | What it does |
| --- | --- |
| `reg[...]` | A register, a port or an address of the hardware, down to the bit |
| `asm!("...")` | Instructions of the processor, with your variables in its registers |
| `volatile!` | Every read and write is done, in the order that you wrote it: for what an interrupt or the hardware changes |
| `atomic!` | One operation that no other thread sees half done |
| `panic!("why")` | Writes the reason and the place, and ends the program |
| `nopanic!` | A function that always comes back |

A register can have a type that says what its bits are, in the place of its size:

```carla
using Parity = enum { none, even = 2, odd };

using Status  = reg[8] { 1: double_speed, 5: ro can_send, 6: w1c sent, 7: ro received };
using Control = reg[8] {
    1..=2: size { five, six, seven, eight } = .eight,      -- `=`: what it has after a reset
    3:     stop { one, two },
    4..=5: parity Parity,
};

const UCSR0A := reg[mem, 0xC0, Status];
const UCSR0C := reg[mem, 0xC2, Control];

void setup = fn() {
    UCSR0C = { size: .eight, parity: .even };       -- one write: the others go to their reset
    UCSR0C = { .., stop: .two };                    -- `..`: the others stay as they are
    UCSR0C.parity = .none;                          -- only this one
    UCSR0A.double_speed = true;                     -- `sent` gets a 0, so it isn't cleaned
    while !UCSR0A.can_send {}
}

-- in main
let made := Control { parity: .odd, stop: .two };   -- without a register, it's a value
io.printf("% %\n", made as uint8, made.parity == .odd);
```

```text
62 1
```

One bit is a `bool`, more are an `enum` or an unsigned integer. `ro` and `wo` are for bits that are only read or only written, and `w1c` for one that is cleaned by writing a 1. Writing an `ro`, a value that doesn't fit, or `..` over a `wo` is an error of compilation. `UCSR0A.*` is what the register has now, to look at many fields with only one read.

A whole peripheral is a `reg` with the offset of each register. Its address can be a number or something that is only known when the program runs, and a function takes it as a pointer:

```carla
using Usart = reg {
    0x0: status Status,
    0x2: control Control,
    0x4: baud uint16,
    0x6: data uint8,
};

const USART0 := reg[mem, 0xC0, Usart];

void open = fn(Usart* port, uint16 baud) {
    port.baud = baud;
    port.control = { size: .eight };
}
void put = fn(Usart* port, uint8 c) {
    while !port.status.can_send {}
    port.data = c;
}
```

Many equal ones are a list: `0x08: channels .[Channel; 7] step 0x14`, and then `DMA1.channels[i].control`.

They can have functions of their own, with `extend`. `self` is the register, or the peripheral:

```carla
extend Usart {
    void put = fn(self, uint8 c) {
        while !self.status.can_send {}
        self.data = c;
    }
    void hello = fn(self) { self.put(72); self.put(105); }
}
```

You don't have to write them. `carla regs` makes them from the file that the manufacturer of the chip gives, SVD (ARM, RISC-V, ESP32) or ATDF (AVR), with the names of the manual:

```shell
carla regs --file STM32F103xx.svd --only USART1,GPIOA --output src/chip.crl
```

`enum` is for any other place too: `.even` takes the type of where it goes, and `as` gives its number.

`asm!` takes the text, then its operands: `{0}` is the first one.

```carla
ulong cycles = fn() {
    asm!("rdtsc", "shl rdx, 32", "or rax, rdx", out(rax) ulong, clobber(rdx))      -- a type: it's the value
}
int ones = fn(ulong x) { asm!("popcnt {0}, {1}", out(reg) int, in(reg) x) }

-- in main
let total := 40;
asm!("add {0}, {1}", inout(reg) total, in(reg) 2);
io.printf("% % %\n", total, ones(0xFF00FF), cycles() > 0);
```

```text
42 16 1
```

| Operand | What it does |
| --- | --- |
| `in(R) value` | The value is in `R` when the text starts. The text can't change it: for that there is `inout` |
| `out(R) place` | What the text leaves in `R` goes to a variable or to `p.*` |
| `out(R) type` | The same, but it's the value of the `asm!`. Only one |
| `inout(R) place` | The two |
| `clobber(R, ...)` | Other registers that the text changes. The flags and the memory are always included |

`R` is a register (`rax`, `xmm0`, `x3`, `r24`, `a8`), or `reg` or `vreg` for any one that is free, general or of floats. An operand has the size of its type, and `{0:32}` asks for another one. Strings with a comma between them, and `;`, are separate lines, and a brace is written twice.

The text is of one processor: Intel's syntax in x86_64, and what its assembler takes in ARM64, AVR, Xtensa and the ones of LLVM. In AVR, `{0:1}` is the second byte. A label is better with only a number (`1:`, `jnz 1b`), because the function can be copied into others.

A `nopanic!` function that panics, or calls something that does, runs the `defer`s and returns zero. It is made at compile time: there is no table to unwind, it works in the microcontrollers, and a program without it pays nothing.

```carla
int halve = fn(int v) { if v % 2 != 0 { panic!("odd"); } v / 2 }
int safe_halve = fn(int v) nopanic! { halve(v) + 100 }

void wait = fn(uint8* status) volatile! { while status.* == 0 {} }      -- reads it every time

-- in main
let ready := 1 as uint8;
wait(&ready);
io.printf("% %\n", safe_halve(8), safe_halve(7));
```

```text
104 0
```

### Principles

- **Explicit and predictable.** No implicit conversions, and no hidden allocations in the core language.
- **A keyword has one meaning**, whatever the context.
- **Tuples instead of structs.** One mechanism for grouping data, with a visible layout.
- **No runtime global variables.** Only compile-time constants are global.
- **A small core.** The standard library is plain Carla on top of it, and you only pay for what you import.
- **Embeddable.** Carla adapts to the host system, not the other way around.

## The standard library

Plain Carla, in `~/.carla/libs`, without the C library. The integers of every size have the same methods, and so do the three kinds of text.

```carla
..@import("numbers");
..@import("text");
..@import("regex");
..@import("math");

-- in main
io.printf("% %\n", 48::gcd(36), 48::count_ones());

let line := "  due 12-25 ";
io.printf("[%] %\n", line.trimmed(), line.contains("due"));

let date := regex.init("(\\d+)-(\\d+)");
defer date.deinit();
if let found, ok := date.find(line); ok { io.printf("% has day %\n", found, date.group(2)); }

if let a, b, count := bhaskara(1.0, -5.0, 6.0); count == 2 { io.printf("% %\n", a, b); }
```

```text
12 2
[due 12-25] 1
12-25 has day 25
2.0 3.0
```

| For | Libraries |
| --- | --- |
| Text | `stdio`, `strings`, `text`, `regex` (in linear time), `json` |
| Numbers | `numbers`, `math` (equations, geometry, statistics, polynomials, matrices), `random` |
| Data | `containers` (vectors and maps), `algo` (sort and search), `concepts` |
| Memory | `memory`, `mem` (copy, fill, compare), `arena`, `nashj` (handles that let it close the gaps) |
| System | `files`, `clock`, `errors`, `sys`, `net/request`, `net/dns` |
| Threads | `threads`, `parallel` and `parallel_math` (sort, search and multiply matrices in all the cores) |
| Boards | `hal`, `embedded` |

### Threads and atomics

`threads` has threads, mutexes, read-write locks, semaphores, signals, channels and workers, on the four systems and on the ESP32. `atomic!` is part of the language, and is a single instruction where the processor has one.

```carla
..@import("threads");

using Post = |int, int|;                              -- a value, and whether it's ready
Post empty = fn() { return 0, 0; }

void writer = fn(Post* p) {
    p->0.* = 42;
    atomic! store(p->1, 1, .release);                 -- who sees the 1 also sees the 42
}
void count = fn(int* total, int from, int to) {
    _ = atomic! add(total, to - from, .monotonic);
}

-- in main
let total := 0;
parallel(10000, ::count, &total);                     -- pieces of 0..10000, in all the cores
io.printf("%\n", total);

let post := empty();
let p := &post;
let t := thread.start(::writer, p);
while atomic! load(p->1, .acquire) == 0 { atomic! pause(); }
io.printf("%\n", p->0.*);
t.join();
```

```text
10000
42
```

The orders are `.monotonic`, `.acquire`, `.release`, `.acq_rel` and `.seq_cst`, which is the default. One that makes no sense for the operation doesn't compile.

### The same program on three boards

`hal` has the pins, serial, PWM, analog, SPI and I2C of the Arduino Uno, the ESP32 and the STM32F103 ("blue pill"):

```carla
-- blink.crl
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
carla build -t avr_atmega328p -M arduino
carla build -t xtensa_lx7 -M esp32
carla build -t llvm --larch:stm32f103
```

It is one HAL, not the only one. A driver written with the concepts of `embedded` (`Pin`, `Serial`, `SpiBus`, `I2cBus`, `Clock`...) takes any type that has the methods, so yours can go in its place:

```carla
-- driver.crl
..@import("embedded");

void pulse = fn<P: Output, C: Clock>(P* pin, C* clock) {
    pin.*.high();
    clock.*.delay_us(10);
    pin.*.low();
}
```

The Uno and the ESP32 were tested on real boards, and the STM32 in an emulator.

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
| [`tests`](./tests) | The standard library, 411 programs that stress threads, atomics and panics, and the programs for the boards |

It compiles to Linux, Windows, macOS and Android, on x86_64 and ARM64, to AVR and to the ESP32, and through an optional LLVM backend to RISC-V, STM32 and any Cortex-M. The targets are defined by Morgana, and the documentation has the list with what each one needs.

## Benchmarks

The same 27 algorithms, single-threaded, each in the fastest high-level code that we found for its language: no `unsafe`, no intrinsics. Zig compiles for the processor of the machine; Rust for any x86_64. The time is the geometric mean, with Carla as 1; lower is better.

| | Carla | Go | Rust | Zig |
| --- | ---: | ---: | ---: | ---: |
| **Time** | **1.00** | 1.52 | 1.04 | 0.95 |
| **Binary size** (`fib`, default build) | **14 KiB** | 2,496 KiB | 4,247 KiB | 3,754 KiB |

Counting a difference of up to 5% as a tie:

| Carla against | Faster | Level | Slower |
| --- | ---: | ---: | ---: |
| Go | 19 | 6 | 2 |
| Rust | 12 | 9 | 6 |
| Zig | 6 | 11 | 10 |

<details>
<summary>Every program, in milliseconds</summary>

| Benchmark | Carla | Go | Rust | Zig |
| --- | ---: | ---: | ---: | ---: |
| `fib` | **192** | 387 | 210 | 246 |
| `ackermann` | **102** | 212 | 127 | 118 |
| `tak` | **489** | 535 | 511 | 508 |
| `nqueens` | **174** | 174 | 169 | 164 |
| `collatz` | **120** | 228 | 70 | 61 |
| `gcd` | **75** | 169 | 52 | 72 |
| `primes` | **56** | 129 | 72 | 61 |
| `modpow` | **24** | 39 | 26 | 25 |
| `fnv` | **305** | 308 | 304 | 304 |
| `crc32` | **408** | 410 | 407 | 408 |
| `strsearch` | **25** | 29 | 26 | 28 |
| `life` | **19** | 257 | 18 | 16 |
| `insertion` | **79** | 144 | 78 | 57 |
| `quicksort` | **149** | 154 | 137 | 132 |
| `heapsort` | **316** | 351 | 341 | 326 |
| `bsearch` | **217** | 200 | 271 | 264 |
| `sieve` | **79** | 86 | 87 | 73 |
| `sum` | **39** | 146 | 67 | 41 |
| `matmul` | **21** | 45 | 35 | 22 |
| `floyd` | **49** | 79 | 83 | 51 |
| `knapsack` | **166** | 178 | 148 | 123 |
| `lcs` | **146** | 113 | 168 | 140 |
| `nbody` | **41** | 44 | 23 | 35 |
| `mandelbrot` | **43** | 76 | 45 | 36 |
| `spectral` | **72** | 119 | 78 | 62 |
| `chase` | **505** | 526 | 517 | 502 |
| `hashtable` | **427** | 433 | 413 | 422 |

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
