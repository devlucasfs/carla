<img align="right" src="./assets/icon.png" alt="Carla Logo" width="120px" height="120px">
<br><br>

# Carla

**Carla** is a compiled systems programming language. You control the memory, the layout of your data and the hardware, with an explicit syntax and few concepts to learn. The same language writes a program for your PC and for an Arduino with 2 KiB of RAM.

```carla
const io := @import("stdio");

@_start
int main = fn() {
    let language := "Carla";
    io.printf("Hello, World in %!\n", language);
    0
}
```

**[Documentation](https://carla-lang.vercel.app)** · [Why Carla exists](#why-carla-exists) · [Getting started](#getting-started) · [The basics](#the-basics) · [Upload](#sending-a-program-to-a-board) · [Registers](#the-registers-of-a-chip-from-its-svd) · [Standard library](#standard-library) · [Ecosystem](#ecosystem)

> [!WARNING]
> **Carla is in alpha.** Expect breaking changes between versions.

## Why Carla exists

C is simple and close to the machine, but it is old. Many of the languages that came after it are bigger, or depend on a compiler infrastructure that they don't control. Carla wants to be **simple, modern and close to the machine**, and to own the whole path from the source code to the binary.

That is why it has its own backend, [Morgana](https://github.com/devlucasfs/morgana), in the place of a mandatory LLVM. A new processor, or a new instruction, can be added without waiting for anyone. Carla adapts to the system where it runs, not the other way around.

The rules behind the language:

- **Explicit.** No implicit conversions, and no hidden allocations in the language.
- **One keyword, one meaning.** It doesn't change with the context.
- **Tuples instead of structs.** There is one way to group data, and you can see its layout.
- **Data first, methods on top.** Data is a plain tuple; `extend` gives it functions. You can write procedural, object-oriented or data-oriented code, or mix them.
- **No global variables at run time.** State belongs to someone. Only constants are global.
- **A small core.** The standard library is written in Carla, and you only import what you use.

Some of these are the taste of the author, and that is on purpose: Carla doesn't try to imitate another language.

## Getting started

Download it from **[carla-lang.vercel.app/downloads](https://carla-lang.vercel.app/downloads)**, or build everything from source with [`install.sh`](./install.sh). It goes to `~/.carla`.

```sh
mkdir hello && cd hello
carla init      # creates the project
carla build     # the program goes to target/
```

```text
hello/
├── src/main.crl          your program
├── target.eva            the project: entry file and targets
├── core/constexpr.lua    values for compile time
└── Sake                  how to assemble and link
```

## The basics

The examples below leave out the imports: `..@import("basic");` and `const io := @import("stdio");`.

### Variables

`let` finds the type by itself. `const` is for constants, and only constants can be outside of the functions. To change the type of a value, use `as`.

```carla
const LIMIT := 100;

@_start
int main = fn() {
    let age := 17;
    age += 1;
    let small := age as byte;
    io.printf("% % %\n", age, small, LIMIT);
    0
}
```

```text
18 18 100
```

### Functions

The type comes first. The last expression, without `;`, is what the function returns.

```carla
int add = fn(int a, int b) { a + b }

@_start
int main = fn() {
    io.printf("%\n", add(2, 3));
    0
}
```

```text
5
```

### Conditions and loops

A condition is always a `bool`. `if` can also be a value, and a `case` never falls into the next one.

```carla
c_strz describe = fn(int status) {
    switch status {
        case 200: "ok"
        case 301, 302: "redirect"
        default: "unknown"
    }
}

@_start
int main = fn() {
    for let i : 0..3 { io.printf("% ", i); }

    let n := 3;
    while n > 0 { n -= 1; }

    let kind := if n == 0 : "zero" else "other";
    io.printf("% %\n", kind, describe(302));
    0
}
```

```text
0 1 2 zero redirect
```

### Tuples and `extend`

A tuple groups data. `extend` adds functions to it, or to any other type, even `int`.

```carla
using Point = |int, int|;

extend Point {
    Point make = fn(int x, int y) { x, y }
    void move = fn(self, int dx) { self->0.* += dx; }
    int sum = fn(self) { self->0.* + self->1.* }
}

extend int { int twice = fn(self) { self.* * 2 } }

@_start
int main = fn() {
    let p := Point.make(3, 4);
    p.move(10);
    io.printf("% %\n", p.sum(), 21::twice());
    0
}
```

```text
17 42
```

`self` is a pointer: `->0` is the address of the first member, and `.*` is what is there.

With an `id` note, the members can have names. `@destruct(self)` declares them, and each one is the member itself:

```carla
using Point = |int `id:"x"`, int `id:"y"`|;

extend Point {
    void move = fn(self, int dx) { @destruct(self); x += dx; }
}

@_start
int main = fn() {
    let p := Point { 3, 4 };
    p.move(10);
    @destruct(p);                       -- of a value, and not of a pointer, they are copies
    io.printf("% %\n", x, y);
    0
}
```

```text
13 4
```

### Errors

There are no exceptions. A function that can fail returns more than one value, and you look at them.

```carla
|int, bool| divide = fn(int a, int b) {
    if b == 0 { return 0, false; }
    a / b, true
}

@_start
int main = fn() {
    if let result, ok := divide(10, 2); ok { io.printf("%\n", result); }
    if let _, ok := divide(1, 0); !ok { io.println("can't divide by zero"); }
    0
}
```

```text
5
can't divide by zero
```

### Pointers and memory

`&` takes an address and `.*` goes to it. There is no garbage collector: what you allocate, you free, and `defer` does it when the block ends.

```carla
..@import("text");

void twice = fn(int* n) { n.* *= 2; }

@_start
int main = fn() {
    let n := 21;
    twice(&n);

    let text := "carla"::upper();       -- allocates
    defer text.deinit();                -- frees, at the end of `main`

    io.printf("% %\n", n, text);
    0
}
```

```text
42 CARLA
```

### Concepts

A concept says what a type must be able to do. It is how one function works with many types.

```carla
concept Shape = T where (int) T.area();

using Square = |int|;
using Box = |int, int|;

extend Shape for Square { int area = fn(self) { self->0.* * self->0.* } }
extend Shape for Box { int area = fn(self) { self->0.* * self->1.* } }

int twice_area = fn<T: Shape>(T shape) { shape.area() * 2 }

@_start
int main = fn() {
    io.printf("% %\n", twice_area(Square { 3 }), twice_area(Box { 4, 5 }));
    0
}
```

```text
18 40
```

### Compile time

`constexpr` chooses the code of each target. What isn't chosen doesn't go to the program.

```carla
c_strz platform = fn() {
    constexpr(runa: os == Linux) { return "linux"; }
    constexpr(runa: os == Windows) { return "windows"; }
    "other"
}

@_start
int main = fn() {
    io.println(platform());
    0
}
```

```text
linux
```

### Hardware

This one blinks the LED of an Arduino Uno, an ESP32 or an STM32F103, without changing a line:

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
carla build -t avr_atmega328p -M arduino
carla upload
```

There is more: `asm!`, `syscall!`, `atomic!`, macros and reflection. All of it is in the **[documentation](https://carla-lang.vercel.app)**.

## Sending a program to a board

### 1. Build and upload

```sh
carla build -t avr_atmega328p -M arduino        # Arduino Uno
carla build -t xtensa_lx6                       # ESP32
carla build -t llvm --larch:stm32f103           # STM32F103
carla upload
```

`carla upload` finds what was built, the board, and a tool that you have installed. When it can't choose, it says what is missing:

| It says that | Do this |
| --- | --- |
| there are programs of more than one microcontroller | Choose one: `carla upload -t avr_atmega328p` |
| there is more than one serial port | Choose one: `carla upload -d /dev/ttyUSB0` |
| you can't open the port | Add your user to the group of the serial ports. The message has the command |
| no program that writes in the chip is installed | Install one of the ones in the message |

`carla upload --list` shows the tools and the serial ports.

### 2. Choose the tool

| Chip | Tools, in the order that they are tried |
| --- | --- |
| AVR | `avrdude` |
| ESP32 | `esptool`, `espflash` |
| STM32 | `probe-rs`, `openocd`, `pyocd`, `st-flash`, `dfu-util` (not in most of the F1), `stm32flash` |
| Any other | `probe-rs`, `openocd`, `pyocd` |

```sh
carla upload --tool openocd --programmer cmsis-dap
carla upload --programmer usbasp                # an AVR without its bootloader
```

### 3. A chip that Carla doesn't build for

`--file` writes a program that was linked somewhere else, and `-m` says the chip. Any name is good, if the tool knows it:

```sh
carla upload -m stm32g431cb --file firmware.elf
carla upload -m rp2040 --file firmware.elf
```

### 4. Your own tool

Write it in the `Sake` of the project. With the name of the chip, `carla upload` uses it by itself; with any other name, call it with `--tool`.

```perl
flash::rp2040 {
    dependencies { }
    runner upload { `picotool load {elf} || touch {failed}` }
}
```

`{elf}`, `{hex}`, `{bin}`, `{device}`, `{baudrate}` and `{chip}` are filled by Carla. Keep the `|| touch {failed}`: it is how Carla knows that the command went wrong.

## The registers of a chip, from its SVD

An SVD is a file where the manufacturer describes every register of a chip. `carla regs` turns it into Carla code, so you don't copy addresses from the manual. For an AVR, it reads the ATDF, which is the same idea.

### 1. Get the file

It comes in the packages of the manufacturer, and [cmsis-svd-data](https://github.com/cmsis-svd/cmsis-svd-data) has many of them. This tutorial uses `STM32F103xx.svd`.

### 2. Make the Carla code

```sh
carla regs --file STM32F103xx.svd --only RCC,GPIOC,USART1 --output src/chip.crl
```

`--only` keeps the file small. If you don't know the names, put any one that doesn't exist: the error lists all of them.

### 3. Read the result

The names are the ones of the manual. Each register is a type that says what its bits are, and each peripheral is a constant with its address:

```carla
using RCC_APB2ENR = reg[32] {
    4: IOPCEN,             -- one bit: it's a `bool`
    -- ...
};
using GPIOA_CRH = reg[32] {
    20..=21: MODE13,       -- more than one: it's a number, or an `enum` when the SVD has names
    22..=23: CNF13 = 1,    -- `=`: what it has after a reset
    -- ...
};

our const GPIOC := reg[mem, 0x40011000, GPIOA_REGS];
```

`ro` is a bit that you can only read, `wo` one that you can only write, and `w1c` one that is cleaned by writing a 1. Doing the opposite is an error of compilation.

### 4. Use it

```carla
..@import("hal");
..@import("./chip.crl");

@_start
int main = fn() {
    hal_start();
    RCC.APB2ENR.IOPCEN = true;                    -- turns the port C on
    GPIOC.CRH = { .., MODE13: 2, CNF13: 0 };      -- pin 13 is an output, the others stay as they are
    while true {
        GPIOC.ODR.ODR13 = !GPIOC.ODR.ODR13;
        delay_ms(500 as uint32);
    }
    0
}
```

There are three ways to write:

| Code | What happens to the other bits |
| --- | --- |
| `USART1.CR1.UE = true;` | They stay as they are |
| `USART1.CR1 = { .., UE: true, TE: true };` | They stay as they are, and it is only one write |
| `USART1.CR1 = { UE: true, TE: true };` | They go to their value of reset |

### 5. Give it functions

A peripheral is a type, so `extend` works. This one is good for every USART that has the same registers:

```carla
extend USART1_REGS {
    void put = fn(self, uint8 c) {
        while !self.SR.TXE {}
        self.DR = { DR: c as uint16 };
    }
}
```

Then, `USART1.put(72);` sends an `H`.

> [!NOTE]
> The code is only as good as the file. The ones of ST, for example, don't say which bits are `w1c`: check the manual when you clean a flag.

## Standard library

It is in [`carla-std`](https://github.com/carla-repos/carla-std), one file for each subject, and is installed in `~/.carla/libs`. `..@import("text");` brings the names of a file to yours, and `const io := @import("stdio");` keeps them behind a name.

```carla
..@import("containers");
..@import("algo");

VEC(ints, int)                          -- a list of `int`, called `ints`

@_start
int main = fn() {
    let list := ints.init();
    defer list.deinit();

    list.push(30);
    list.push(10);
    list.push(20);
    sort(list.items(), list.size());

    for let i : 0..3 { io.printf("% ", list.at(i as ulong)); }
    io.println("");
    0
}
```

```text
10 20 30 
```

**Text**

| File | What it has |
| --- | --- |
| `basic` | The start of most programs: brings `strings` |
| `stdio` | `print`, `println`, `printf`, `sprintf` |
| `strings` | The types `string` and `heap_string` |
| `text` | Search, split, trim, replace, upper and lower case, conversion to numbers |
| `regex` | Regular expressions, in linear time |
| `json` | `@json`: from a value to JSON, and back |

**Numbers**

| File | What it has |
| --- | --- |
| `numbers` | Methods of the integers: `min`, `pow`, `gcd`, `sqrt`, bits, bases |
| `math` | Methods of the floats, equations, geometry, statistics, polynomials |
| `random` | Random numbers from a seed (not for passwords) |
| `linalg` | Vectors, matrices and tensors of any size |
| `linalg_small` | `vec2` to `vec4`, `mat3`, `mat4` and `quat`, for graphics and games |

**Data and memory**

| File | What it has |
| --- | --- |
| `containers` | Lists and maps of any type |
| `algo` | Sort, search, minimum, maximum, sum |
| `concepts` | Ready concepts: `Ordered`, `Equal`, `Number`, `Printable`... |
| `memory` | `alloc`, and `dump` to free |
| `mem` | Copy, fill, compare and search bytes |
| `arena` | Many small allocations that end together |
| `nashj` | One region of memory, with handles |

**System**

| File | What it has |
| --- | --- |
| `files` | Read, write, rename and remove files; folders |
| `clock` | Time and `sleep` |
| `errors` | The type `error`, a text that says what failed |
| `net/request`, `net/dns` | TCP connections and DNS, only on Linux x86_64 for now |

**Threads**

| File | What it has |
| --- | --- |
| `threads` | Threads, mutexes, semaphores, channels, workers |
| `parallel` | What `algo` does, in all the cores |
| `parallel_math`, `parallel_linalg` | Matrices, in all the cores |

**Boards**

| File | What it has |
| --- | --- |
| `hal` | Pins, serial, PWM, analog, SPI, I2C and Wi-Fi (only where the chip has it) |
| `embedded` | Concepts to write drivers that work with any board |

The other files (`entry`, `panic`, `sys`, `floats`, `wide`...) are the inside of these, or come by themselves when they are needed.

## Ecosystem

Carla is made of small projects, and each one does one thing.

| Project | What it is |
| --- | --- |
| **Carla** | The language and its compiler, in Rust (this repository) |
| [**Morgana**](https://github.com/devlucasfs/morgana) | The backend, which makes the machine code |
| [**Norn**](https://github.com/devlucasfs/norn) | The precompiler, for macros |
| [**Runa**](https://github.com/devlucasfs/runa) | Compile time, based on Lua, behind `constexpr` |
| [**Eva**](https://github.com/carla-repos/eva) | The configuration language of `target.eva` |
| [**Samar**](https://github.com/devlucasfs/samar) | The build language of the `Sake` file |
| [**carla-zed**](https://github.com/devlucasfs/carla-zed) | The extension for the Zed editor. Others can use `carla lsp` |

It compiles to Linux, Windows, macOS and Android, on x86_64 and ARM64, and to AVR and the ESP32. With the optional LLVM backend, also to RISC-V and STM32. `carla build -t wasm64-web` makes a page for the browser, with a WebAssembly backend that needs nothing else.

The code of a build is kept in `target/.cache`, and a program that didn't change only has to be linked again. What changes the code (the program, the target, the processor, the version of Carla) makes another entry, so there is nothing to clean. `carla build --no-cache` makes all of it again.

A build for this machine (`"auto"`, the default) uses everything that its processor has, such as AVX2 and BMI2, and may not run in an older one. To give the program to others, name the target (`carla build -t x86_64-linux`) or use `carla build --cpu baseline`: it runs in any x86_64, and its vector loops still ask for AVX2 when they run. In a `constexpr`, `avx2` and `bmi2` are 1 when the program is only for processors that have them.

`carla help` shows every command, and [`benchmarks`](./benchmarks) compares Carla with Go, Rust and Zig in 40 programs.

## License

See [LICENSE](./LICENSE).
