<img align="right" src="./assets/icon.png" alt="Carla Logo" width="120px" height="120px">
<br><br>

# Carla

**Carla** is an embeddable, multi-paradigm systems programming language with extensible code generation. It gives you direct control over memory, syscalls and data layout, with an explicit syntax and a small set of abstractions: tuples, extensions, concepts and compile-time type reflection.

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

> [!WARNING]
> **Carla is in alpha.** Expect breaking changes between versions, `TODO`s in the code and some debug messages in **Portuguese**. What doesn't work yet is listed in [Known limitations](#known-limitations).

## Contents

- [Getting started](#getting-started)
- [Language tour](#language-tour): [variables](#variables-and-constants) · [types](#types) · [functions](#functions-and-returns) · [if](#if-and-else) · [switch](#switch) · [loops](#loops) · [value blocks](#value-blocks) · [defer](#defer)
- [Data](#data): [tuples](#tuples) · [arrays](#arrays) · [pointers](#pointers) · [extensions](#extensions)
- [Abstraction](#abstraction): [concepts](#concepts) · [overloads](#overloads) · [variadics](#variadic-functions) · [namespaces](#namespaces-and-aliases) · [macros](#macros)
- [Type reflection](#type-reflection): [notes](#notes) · [builtins](#builtins) · [JSON](#json)
- [Imports](#imports) · [Compile-time evaluation](#compile-time-evaluation) · [Low level](#low-level)
- [Projects and tooling](#projects-and-tooling) · [Benchmarks](#benchmarks) · [Design](#design-philosophy) · [Architecture](#architecture)
- [Known limitations](#known-limitations)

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

`@_start` imports `entry`, the module that provides the entry point that calls `main`.

> [!NOTE]
> To keep the other examples short, they leave out `..@import("basic");`, `const io := @import("stdio");` and the `main` function. Lines after `-- in main` go inside `main`.

## Language tour

### Variables and constants

```carla
const limit := 4 * 1024;      -- compile-time constant

-- in main
let a := 5;                   -- inferred type
int b = 6;                    -- explicit type
int c;                        -- declared now, assigned later
c = a + b;
c += 1;
c++;
io.printf("% %\n", c, limit);
```

```text
13 4096
```

Comments start with `--`. Integers can be decimal, hexadecimal (`0xFF`) or octal (`0o17`). Numbers with a point or an exponent (`1.5`, `1e-9`) are floating point, and are `float64` unless they are used with another type.

A constant has no address: each use of it is the value itself, so it can also be the size of an array (`.[int; limit]`). `const name: type = value;` states the type. A constant declared inside a function ends with its block, and one at the top level belongs to its file (see [Imports](#imports)).

There are **no implicit conversions** between types. A literal adapts to the type it is used with; anything else needs `as`:

```carla
-- in main
let big := 300;
let small := big as ubyte;
io.printf("%\n", small);
```

```text
44
```

Two details about precedence: expressions are grouped with `.( )`, and `as` reads a whole type, so write `.(x as int) * 2`. Without the group, `int *` would be read as a pointer type.

### Types

| Types | Meaning |
| --- | --- |
| `int`, `uint` | Signed / unsigned integer with the size of the target's word |
| `int8` `byte` `ibyte`, `uint8` `ubyte` `char` | 8 bits |
| `int16` `short` `ishort`, `uint16` `ushort` | 16 bits |
| `int32` `word` `iword`, `uint32` `uword` | 32 bits |
| `int64` `long` `ilong`, `uint64` `ulong` | 64 bits |
| `int128`, `int256`, `int512`, `int1024`, `int2048`, and the same with `uint` | 128 to 2048 bits, [where the target has them](#numbers-of-more-than-64-bits) |
| `float16` `half`, `float32` `float`, `float64` `double` | IEEE 754 floating point with 16, 32 and 64 bits |
| `float128`, `float256`, `float512`, `float1024` | Floating point with 34, 71, 147 and 300 digits, where the target has the integers of twice the size |
| `bool` | `true` / `false` |
| `T*`, `generic_ptr`, `fn_ref` | Typed pointer, untyped pointer, function address |
| `c_strz` | NUL-terminated text (the type of `"..."`) |
| `string`, `heap_string` | Length and pointer, from `@import("basic")` |
| `\|A, B\|`, `.[T; N]` | Tuple, array |

`using Name = Type;` gives a type a name.

Floating point has `+ - * / %`, the comparisons, `++`, `--` and `as` to and from the integers (which drops the fraction):

```carla
-- in main
let third := 1.0 / 3.0;
let small := third as float;
io.printf("% % %\n", third, small, .(third * 10.0) as int);
```

```text
0.3333333333333333 0.33333334 3
```

They print with the fewest digits that give the same number back.

#### Numbers of more than 64 bits

They are ordinary numbers: the same operators, `as`, literals, arrays, tuples, `switch`, `printf` and `@json`.

```carla
-- in main
let big := .(1 as uint256) << 200;
int1024 debt = -5;
float128 third = .(1 as float128) / 3;
io.printf("%\n%\n%\n", big + 1, debt * 1000000007, third);
```

```text
1606938044258990275541962092341162602522202993782792835301377
-5000000035
0.3333333333333333333333333333333333
```

Each target has its own limit: Carla asks Morgana how big the integers it can operate are, and only then the types exist. x86_64 and LLVM go up to 2048 bits, AVR and Xtensa up to 64. A float needs integers of twice its size, so `float1024` is there because `uint2048` is. Using a type that the target doesn't have is a compile error.

Integers are native: a sum is a chain of `adc`, a product uses `mul`, and copies, `&`, `|`, `^` and equality go 128 bits at a time through SSE2. A carry can't cross the lanes of a SIMD register, which is why sums don't use it. No processor has these floats, so their operations are functions of the library `wide`, made with those integers and rounded once, to the nearest. They are much slower than `float64`.

A literal that doesn't fit in an `int` takes the smallest wide type that holds it. A wide float takes every digit of its literal, but a value already calculated as `float64` isn't accepted: write `.(1 as float128) / 3`, and not `1.0 / 3.0`.

### Functions and returns

A function is a declaration whose value is a `fn`. There are three ways to return:

```carla
int implicit = fn(int x) { x + 1 }            -- last expression, no `;`
int explicit = fn(int x) { return x + 2; }    -- keyword, always with `;`
int one_line = fn(int x) -> x + 3;            -- single expression

-- in main
io.printf("% % %\n", implicit(1), explicit(1), one_line(1));
```

```text
2 3 4
```

**Implicit return:** the last expression of the body is the result when it has *no* `;`. With a `;` it is only a statement.

**`return`** leaves the function right there, so it is the one to use for early exits:

```carla
int clamp = fn(int x) {
    if x > 100 : return 100;
    if x < 0 : return 0;
    x
}

-- in main
io.printf("% % %\n", clamp(500), clamp(-3), clamp(42));
```

```text
100 0 42
```

**Several values** are returned as a tuple, and both forms work, with or without the keyword:

```carla
|int, bool| find = fn(int x) {
    if x > 2 { return x * 2, true; }
    0, false
}

-- in main
if let value, ok := find(4); ok { io.printf("%\n", value); }
```

```text
8
```

### If and else

```carla
c_strz size_of = fn(int x) {
    if x > 100 { "big" } else if x > 10 { "medium" } else { "small" }
}

-- in main
io.println(size_of(50));
```

```text
medium
```

As above, an `if` with an `else` can be the value of a function or block, as long as every branch has the same type. Conditions must be `bool`: write `x != 0`, not `x`.

#### Without a block

`:` replaces the braces when the body is a single statement:

```carla
int pick = fn(int x) { if x > 3 : 10 else : 20 }

-- in main
let x := 5;
if x > 3 : io.println("big");
if x > 9 : io.println("huge"); else : io.println("not huge");
if x == 1 : io.println("one"); else if x == 5 : io.println("five"); else : io.println("other");
io.printf("% %\n", pick(5), pick(1));
```

```text
big
not huge
five
10 20
```

Calls, `return`, `break` and `continue` can follow the `:`. Declarations, assignments and `++` / `--` need `{ }`.

#### With a binding

An `if` can bind names before testing its condition. `let` keeps them inside the `if`; `var` leaves them in the surrounding scope. `_` ignores a value.

```carla
|int, c_strz| parse = fn(int x) {
    if x < 0 { return -1, "negative number"; }
    x, nullptr
}

-- in main
if let value, err := parse(-4); err != nullptr { io.println(err); }

if var n, _ := parse(8); false {}
io.printf("%\n", n);
```

```text
negative number
8
```

`if var ...; false {}` is the idiom for destructuring a tuple into the current scope. With notes, [`@destruct`](#destruct) is shorter.

### Switch

```carla
c_strz describe = fn(int status) {
    switch status {
        case 200: "ok"
        case 301, 302: "redirect"
        case let code where code >= 500: "server error"
        default: "unknown"
    }
}

-- in main
io.println(describe(200));
io.println(describe(302));
io.println(describe(503));
io.println(describe(404));
```

```text
ok
redirect
server error
unknown
```

| Form | Matches |
| --- | --- |
| `case 1:` | One value |
| `case 1, 2, 3:` | Any of the values |
| `case 1, 2 where cond:` | One of the values, if the guard is also true |
| `case let x:` | Anything, with the value bound to `x` |
| `case let x where cond:` | Anything that passes the guard |
| `default:` | Whatever is left |

Cases are tested in order and **never fall through**, so there is no `break`. An arm can have several statements, and without a `default` an unmatched value simply does nothing:

```carla
-- in main
let x := 3;
switch x {
    case 2, 3 where x != 3: io.println("guarded");
    case 3:
        io.println("first");
        io.println("second");
}
```

```text
first
second
```

### Loops

#### While

```carla
int next = fn(int x) { x + 1 }

-- in main
let i := 0;
while i < 3 { i++; }

while let n := next(i); n < 8 { i = n; }    -- the binding runs again on every turn
io.printf("%\n", i);
```

```text
7
```

#### Repeat ... while

Runs the body first and tests afterwards, so it always runs at least once. The final `;` is required.

```carla
-- in main
let i := 10;
repeat {
    io.printf("i is %\n", i);
    i++;
} while i < 3;
```

```text
i is 10
```

#### For

```carla
-- in main
for let i : 0..3 { io.printf("% ", i); }             -- range, end not included
for 0..2 { io.print("x "); }                          -- no variable
for int i = 0; i < 6; i += 2 { io.printf("% ", i); }  -- C style
io.println("");
```

```text
0 1 2 x x 0 2 4
```

`break` and `continue` work in every loop, and all of them accept the `:` form:

```carla
void tick = fn(int* n) { n.* += 1; }

-- in main
let n := 0;
while n < 3 : tick(&n);
repeat : tick(&n); while n < 5;

for let i : 0..10 {
    if i == 1 : continue;
    if i == 4 : break;
    io.printf("% ", i);
}
io.printf("n=%\n", n);
```

```text
0 2 3 n=5
```

### Value blocks

A variable can be computed by its own block. The block states its type, `{ type -> ... }`, and its last expression is the value. Names declared inside don't leak out.

```carla
-- in main
let age := 20;

let next_decade := { int ->
    let tens := age / 10;
    tens * 10 + 10
};

let label := { c_strz ->
    switch age {
        case let n where n < 18: "minor"
        default: "adult"
    }
};

io.printf("% %\n", next_decade, label);
```

```text
30 adult
```

### Defer

Runs a call when the function ends, last one first.

```carla
void bye = fn(c_strz who) { io.println(who); }

-- in main
defer bye("first deferred");
defer bye("second deferred");
io.println("body");
```

```text
body
second deferred
first deferred
```

## Data

### Tuples

Carla has no `struct` or `union`: data is grouped in tuples, laid out in declaration order.

```carla
using Person = |int, c_strz|;

Person make = fn() { 7, "Lucas" }
void birthday = fn(Person* p) { p->0.* += 1; }

-- in main
let p := make();
birthday(&p);

let q := .(Person { 30, "Ana" });      -- built in place

if let age, name := p; true { io.printf("% %\n", name, age); }
if let age, name := q; true { io.printf("% %\n", name, age); }
```

```text
Lucas 8
Ana 30
```

`p->0` is a pointer to member 0 and `p->0.*` is the member itself, to read or write.

### Arrays

```carla
-- in main
let a := .[int32; 3] { 1, 2, 3 };
a[1] = 20;

let sum := 0 as int32;
for let i : 0..3 { sum += a[i]; }

let buffer := .[ubyte; 16] {::};      -- only reserves the space
buffer[0] = 9;

io.printf("% %\n", sum, buffer[0]);
```

```text
24 9
```

### Pointers

```carla
-- in main
let x := 1;
let p := &x;        -- address of a variable
p.* = 10;           -- write through it
let t := &&5;       -- address of a temporary
io.printf("% %\n", x, t.*);
```

```text
10 5
```

The null pointer is `nullptr`. Heap memory comes from `alloc(size)` and goes back with `dump(ptr)`.

### Extensions

`extend` attaches functions to any type, including the built-in ones. `self` is always a pointer to the value.

```carla
using Person = |int, c_strz|;

extend Person {
    Person make = fn(int age, c_strz name) { age, name }
    void birthday = fn(self) { self->0.* += 1; }
    void show = fn(self) {
        if let age, name := self.*; true { io.printf("% is %\n", name, age); }
    }
}

extend int {
    int twice = fn(self) { self.* * 2 }
}

-- in main
let p := Person.make(14, "Lucas");     -- no self: called on the type
p.birthday();
p.show();
Person.show(&p);                        -- the same call, written out
Person.make(3, "Ana")::show();          -- `::` accepts a temporary
io.printf("%\n", 21::twice());
```

```text
Lucas is 15
Lucas is 15
Ana is 3
42
```

Extending `.[T; N]` covers arrays of every length, and `N` is available inside:

```carla
extend .[int32; N] {
    int32 sum = fn(self) {
        let total := 0 as int32;
        for let i : 0 as ulong..N { total += self.*[i]; }
        total
    }
}

-- in main
let a := .[int32; 3] { 1, 2, 3 };
io.printf("%\n", a.sum());
```

```text
6
```

## Abstraction

### Concepts

A concept lists the extended functions a type must have, each one with its return type. A function declared with `fn<T>(T: Concept name)` accepts any type that satisfies it, and this is checked at compile time.

```carla
concept Scalable = T where (int) T.twice && (int) T.half;

extend int {
    int twice = fn(self) { self.* * 2 }
    int half = fn(self) { self.* / 2 }
}

extend int32 {
    int twice = fn(self) { .(self.* as int) * 2 }
    int half = fn(self) { .(self.* as int) / 2 }
}

int both = fn<T>(T: Scalable v) { v.twice() + v.half() }

-- in main
let a := 10;
let b := 20 as int32;
io.printf("% %\n", both(a), both(b));
```

```text
25 50
```

A type that lacks one of the functions is rejected:

```text
Type `bool` does not satisfy concept `Scalable`: missing extended method `.twice`
```

For now the value has to fit in a machine word. To use a concept with a tuple, extend a pointer to it:

```carla
concept Shape = T where (int) T.area;

using Square = |int, int|;
using SquareRef = Square*;

extend SquareRef {
    int area = fn(self) {
        let p := self.*;
        return .(p->0.*) * .(p->1.*);
    }
}

Square make = fn(int w, h) { w, h }
int double_area = fn<T>(T: Shape s) { s.area() * 2 }

-- in main
let s := make(3, 4);
io.printf("%\n", double_area(&s as SquareRef));
```

```text
24
```

### Overloads

Functions can share a name when their parameters differ. The arguments choose which one runs.

```carla
void show = fn(c_strz text) { io.println(text); }
void show = fn(int n) { io.printf("number %\n", n); }

-- in main
show("text");
show(5);
```

```text
text
number 5
```

### Variadic functions

`[]T` takes any number of `T`s, as a tuple with the count and a pointer to the first. `[]dyn` takes values of any type, with their type names. Without a name, the parameter is called `varargs`.

```carla
int sum = fn([]int nums) {
    if var count, list := nums; false {}
    let total := 0;
    for let i : 0 as ulong..count { total += list[i]; }
    total
}

void kinds = fn([]dyn) {
    if var count, types, values := varargs; false {}
    for let i : 0 as ulong..count { io.println(types[i]); }
}

-- in main
io.printf("% %\n", sum(1, 2, 3), sum());
kinds(1, "a", true);
```

```text
6 0
int
c_strz
bool
```

### Namespaces and aliases

```carla
namespace math {
    int twice = fn(int x) { x * 2 }
    int four_times = fn(int x) { twice(twice(x)) }
    namespace deep { int thrice = fn(int x) { x * 3 } }
}

set_symbol! dup = math.twice;        -- another name for the same symbol
set_symbol! m = math;                -- works for namespaces too

-- in main
io.printf("% % % %\n", math.four_times(2), math.deep.thrice(2), dup(4), m.twice(5));
```

```text
8 6 8 10
```

### Macros

The precompiler expands `@define` and `@for`, which is handy to repeat an `extend` over many types:

```carla
@define SQUARE(T) {
    extend T { T square = fn(self) { self.* * self.* } }
}

@for t in (int, int32) { SQUARE($t) }

-- in main
let x := 5;
io.printf("%\n", x.square());
```

```text
25
```

## Type reflection

Carla can inspect types **at compile time**: names, sizes, offsets and the notes of each tuple member. The results are plain values in your program, so there is no runtime type information to carry around.

### Notes

A tuple member can have a note between backticks: `key:"value"` pairs separated by spaces, like Go's struct tags. Notes are metadata and never change the type, its layout or its identity.

```carla
using Person = |int `id:"id" json:"user_id"`, byte `id:"age" json:"years"`|;

-- in main
io.println(@note(Person, 1, "json"));
```

```text
years
```

By convention, `id` is the member's name and `json` is its key in JSON. Any other key is yours to use.

### Builtins

`T / v` means that the builtin accepts either a type or a value. Indexes and keys must be literals.

| Builtin | Gives |
| --- | --- |
| [`@typeof(v)`](#typeof) | The type of `v`, usable where a type goes |
| [`@typename(T / v)`](#typename) | `c_strz` with the name of the type |
| [`@sizeof(T / v)`](#sizeof-alignof-and-offsetof) | Size in bytes |
| [`@alignof(T / v)`](#sizeof-alignof-and-offsetof) | Alignment in bytes |
| [`@offsetof(T / v, i)`](#sizeof-alignof-and-offsetof) | Offset of member `i` in bytes |
| [`@typeinfo(T / v)`](#typeinfo) | `\|c_strz name, int size, int align, int fields\|` |
| [`@fieldinfo(T / v, i)`](#fieldinfo) | `\|c_strz type, int offset, int size, c_strz note\|` |
| [`@note(T / v, i, "key")`](#note-and-hasnote) | `c_strz` with the value of a key |
| [`@hasnote(T / v, i, "key")`](#note-and-hasnote) | `bool` |
| [`@fieldindex(T / v, "key", "value")`](#fieldindex) | Index of the member with that note |
| [`@field(ptr, "key", "value")`](#field) | The member itself, to read or write |
| [`@destruct(v)`](#destruct) | Declares one variable per member |
| [`@json(v / ptr)`](#json) | `heap_string` with the value as JSON |

The examples below use these declarations:

```text
using Person = |int `id:"id" json:"user_id"`, byte `id:"age" json:"years"`|;
Person make = fn() { 7, 14 as byte }
```

#### typeof

```carla
-- in main
let p := make();
@typeof(p) copy = p;
io.println(@typename(copy));
```

```text
Person
```

#### typename

```carla
-- in main
let n := 5;
io.println(@typename(Person));
io.println(@typename(byte*));
io.println(@typename(n));
```

```text
Person
byte*
int
```

#### sizeof, alignof and offsetof

```carla
-- in main
io.printf("% % %\n", @sizeof(Person), @alignof(Person), @offsetof(Person, 1));
```

```text
16 8 8
```

#### typeinfo

`fields` is 0 when the type isn't a tuple.

```carla
-- in main
if let name, size, align, fields := @typeinfo(Person); true {
    io.printf("%: size %, align %, % fields\n", name, size, align, fields);
}
```

```text
Person: size 16, align 8, 2 fields
```

#### fieldinfo

```carla
-- in main
if let type, offset, size, note := @fieldinfo(Person, 1); true {
    io.printf("% at %, % byte, %\n", type, offset, size, note);
}
```

```text
byte at 8, 1 byte, id:"age" json:"years"
```

#### note and hasnote

`@note` is a compile error when the key doesn't exist.

```carla
-- in main
io.println(@note(Person, 0, "json"));
if @hasnote(Person, 0, "xml") : io.println("has xml"); else : io.println("no xml");
```

```text
user_id
no xml
```

#### fieldindex

```carla
-- in main
io.printf("%\n", @fieldindex(Person, "id", "age"));
```

```text
1
```

#### field

Finds a member by its note instead of its position, through a pointer. It is the real member, not a copy, so it can also be assigned.

```carla
byte age_of = fn(Person* p) { return @field(p, "id", "age"); }
void set_age = fn(Person* p) { @field(p, "id", "age") = 30; }

-- in main
let p := make();
set_age(&p);
io.printf("%\n", age_of(&p));
```

```text
30
```

#### destruct

Declares a variable for each member, named after its `id` note or after another key. Members without that note are skipped.

```carla
-- in main
let p := make();

@destruct(p);
io.printf("% %\n", id, age);

@destruct(p, "json");
io.printf("% %\n", user_id, years);
```

```text
7 14
7 14
```

### JSON

`@json(value)` serializes any supported type. It is built on the same reflection: the compiler walks the type and writes the keys and offsets into the program, and the `json` module only appends to a buffer.

```carla
..@import("json");

using Address = |string `json:"street"`, uint16 `json:"number"`|;
using Person = |int `id:"id" json:"user_id"`, byte `id:"age"`,
                Address `json:"address"`, int `json:"-"`|;

Person make = fn() {
    7, 14 as byte, Address { "Main \"St\""::to_string(), 12 as uint16 }, 999
}

-- in main
let p := make();
let text := @json(p);
defer text.deinit();
io.println(text);

let nums := .[int32; 3] { 1, -2, 3 };
let list := @json(nums);
defer list.deinit();
io.println(list);
```

```text
{"user_id":7,"age":14,"address":{"street":"Main \"St\"","number":12}}
[1,-2,3]
```

| Carla | JSON |
| --- | --- |
| Tuple with `json` or `id` notes | Object. The key is the `json` note, or else the `id` one |
| Member with `json:"-"` | Left out |
| Tuple without those notes, array | Array |
| Integers of any size, `char` | Number, with all the digits |
| `float16` to `float1024` | Number, or `null` for an infinity or a NaN |
| `bool` | `true` / `false` |
| `string`, `heap_string`, `c_strz` | Escaped string, or `null` for a null pointer |

The result is allocated, so free it with `.deinit()`. Inside an extension, use `@json(self)`. Pointer members, repeated keys and members without a name are compile errors.

## Imports

```carla
const io := @import("stdio");     -- everything under the name `io`
..@import("strings");             -- straight into this file, like a C #include

-- in main
io.println("imported");
```

```text
imported
```

A name is a library of `~/.carla/libs`. A path that starts with `./` is a file, relative to the one that imports it: `@import("./shapes.crl")`.

Functions and types are visible to whoever imports their file. Constants, the names given to imports and the macros of `@define` and `@match` are private to it, unless they are declared with `our`:

```carla
-- shapes.crl
const half_turn := 180;           -- only for this file
our const sides := 4;             -- also `shapes.sides` outside
our @define AREA(a, b) { a * b }  -- `AREA` can be used by who imports this file
our ..@import("./colors.crl");    -- passes on what `colors.crl` exposes with `our`
```

- A file is compiled only once, even if several files import it. To repeat it at each `..@import`, start the file with `@pragma always`.
- Macros also go the other way: the imported file starts with all the macros that the importing one has at that line, `our` or not. It can define its own with the same names.
- Inside a library, `@outside { ..@import("strings"); }` keeps those imports out of the namespace the library is imported into.

The standard library is deliberately small:

| Module | Contents |
| --- | --- |
| `basic` | The essentials, currently `strings` |
| `strings` | `string`, `heap_string`, `trim`, conversions |
| `stdio` | `print`, `println`, `printf`, `sprintf`, buffered output |
| `memory` | `alloc`, `dump` |
| `json` | Runtime half of `@json` |
| `floats` | Text of floating point numbers, used by `stdio` and `json` |
| `wide`, `wide_text` | Operations and text of the [numbers of more than 64 bits](#numbers-of-more-than-64-bits). They are imported by themselves, only into programs that have those numbers |
| `errors` | The `error` type and `err()` / `what()` |
| `sys` | `read`, `write` |
| `net/request`, `net/dns` | TCP client and DNS lookup |
| `entry` | Program entry point |

In `printf`, `%` takes the next argument, `%:N` takes argument `N` (from 0) and `%%` prints a percent sign.

## Compile-time evaluation

`constexpr` includes a block only when its condition is true for the target, so the other implementations never reach the program. Conditions are Lua expressions, evaluated by [Runa](#architecture) with the definitions in `core/constexpr.lua`, which each project can change.

```carla
c_strz platform = fn() {
    constexpr(runa: os == Linux) { return "linux"; }
    constexpr(runa: os == Windows) { return "windows"; }
    "other"
}

-- in main
io.println(platform());
```

```text
linux
```

## Low level

```carla
void hello = fn() { io.println("called through a fn_ref"); }
void run = fn(fn_ref callback) { fn callback(); }

-- in main
syscall! 0x1(1, "straight from the kernel\n", 25);     -- Linux x86_64 `write`
run(::hello);                                           -- `::name` is a function's address
```

```text
straight from the kernel
called through a fn_ref
```

| Keyword | Use |
| --- | --- |
| `syscall! 0xNN(...)` | Direct system call |
| `extern T name = fn(...);` | Declares a function defined elsewhere |
| `export T name = fn(...) {...}` | Keeps the raw symbol name, without ABI mangling |
| `sizeof(T)` | Size of a type, the short form of `@sizeof` |

## Projects and tooling

```text
workspace/
├── src/main.crl          entry file
├── core/constexpr.lua    compile-time definitions
├── target.eva            project configuration (entry file, targets, precompiler)
├── Sake                  build operations
└── target/               generated artifacts
```

| Command | Description |
| --- | --- |
| `carla init` | Makes the current folder a Carla project |
| `carla build` | Compiles the project (`-t` target, `-m` entry file, `-o` output formats, `-l` libs) |
| `carla upload` | Flashes the program to a microcontroller (`-t` target, `-m` board, `-d` device, `-b` baud rate) |
| `carla pkg` | Installs (`-i author@lib`) or updates (`-u author@lib`) packages; `-g` uses the global libs path |
| `carla version`, `carla help` | Version, and every command with its flags |

### Publishing a package

`carla pkg -i author@lib` clones the repository and:

- with a `lib-binaries` folder, copies the library that is already there, and compiles nothing. Each file is `lib<repository>-<target>.<so|dll|dylib>`, as `libfoo-x86_64-linux.so` and `libfoo-x86_64-windows.dll`. The one of your machine is installed as `libfoo.so`, together with the ones of the same architecture for the other systems;
- without it, builds the project of its `target.eva` and copies the libraries that come out.

In both, `include.h.crl` (in the root, in `lib-binaries` or in `src`) is installed as `<repository>.h.crl`.

| | Libraries | Header | Import |
|---|---|---|---|
| in the project | `./libs` | `./libs` | `@import("./../libs/foo.h.crl")`, from `src` |
| `-g` | `~/.carla/shared` | `~/.carla/libs` | `@import("foo.h")` |

Then add `shared:foo` to the `libs` of the artifact.

### `target.eva`

Written in **Eva**, a declarative configuration language with namespaces, lists, references and functions such as `env("HOME")`:

```eva
@target
main: "src/main.crl"
constexpr: "core/constexpr.lua"
artifacts: [ "auto" ]
```

`"auto"` builds for the current machine. List several targets to cross-compile the same code.

### `Sake`

Written for **Samar**, the build language that connects the compiler to assemblers, linkers and other tools. A new project only inherits the default rules, and can override them:

```Sake
amends "{env:HOME}/.carla/Basic"

runner binary {
    `as {file} -o {object}`
    `ld {object} -o {elf}`
}
```

It can also declare dependencies for each architecture and OS, and rules for missing tools.

## Benchmarks

The same algorithm written the same way in each language, single-threaded. Times are in milliseconds, the median of 10 runs of the whole process; lower is better.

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
| **Geometric mean** (Carla = 1, lower is better) | **1.00** | 1.26 | 1.04 | 1.07 |
| **Binary size** (`fib`, default build) | **14 KiB** | 2,496 KiB | 4,247 KiB | 3,754 KiB |

Over the 27 programs, Go takes 1.26 times Carla's time on average, Zig 1.07 and Rust 1.04. Counting a difference of up to 5% as a tie:

| Carla against | Faster | Level | Slower |
| --- | ---: | ---: | ---: |
| Go | 15 | 12 | 0 |
| Rust | 8 | 16 | 3 |
| Zig | 5 | 19 | 3 |

It still loses by more than 5% in `fib` (6% to Rust), `knapsack` (9% to Rust), `nbody` (9% to Rust), `fib` (6% to Zig), `nqueens` (5% to Zig), `nbody` (49% to Zig). Carla's binaries are the smallest by a wide margin, although the other sizes include debug information and symbols that can be stripped.

- **Machine:** AMD Ryzen 5 4600G, Linux x86_64, `powersave` governor, each program pinned to one core.
- **Compilers:** this repository's Carla with a Morgana that has the x86_64 optimizer (`x86_64-linux/optimize.hpp` and `regalloc.hpp`), Go 1.27.5, Rust 1.96.0 (`-C opt-level=3`), Zig 0.17.1 (`-O ReleaseFast`).
- **Input:** `n` is read at run time, so no compiler can solve the problem while building. Every run checks that all languages print the same result.
- **Jai** isn't in the table because its compiler is in closed beta and wasn't available to measure.

These are small programs, not whole applications. Three of them use floating point (`nbody`, `mandelbrot` and `spectral`, all with `float64`); `nbody` has its own square root, the same in every language, because Carla doesn't have one yet. The sources are in [`benchmarks/`](./benchmarks); to repeat the measurements:

```sh
python3 benchmarks/run.py                       # everything, about 7 minutes
python3 benchmarks/run.py --only fib quicksort  # just some of them
python3 benchmarks/run.py --cache               # measures only Carla again, the others come from the last --cache run
CARLA=path/to/carla python3 benchmarks/run.py   # with another Carla binary
```

## Design philosophy

- **Explicit and predictable.** No implicit conversions, and no hidden allocations in the core language.
- **A keyword has one meaning**, whatever the context.
- **Tuples instead of structs.** One mechanism for grouping data, with a visible layout.
- **No runtime global variables.** State belongs to an instance or to an execution context. Only compile-time constants are global.
- **Multi-paradigm.** Procedural, object-oriented and data-oriented code can be mixed. The usual pattern is OOP on top of DOD: define the data as a tuple, then extend it.
- **A small core.** The standard library is closer to C's than to a large runtime's. Hardware abstraction layers are planned for the primary architectures, with the others left to community libraries.
- **Embeddable.** Carla should adapt to the host system, not the other way around.

## Architecture

| Component | Role |
| --- | --- |
| **Carla** | The language and its compiler (this repository) |
| [**Morgana**](https://github.com/devlucasfs/morgana) | Machine-code backend. Carla doesn't depend on LLVM or QBE |
| [**Runa**](https://github.com/devlucasfs/runa) | Lua-based compile-time environment, used by `constexpr` |
| [**Norn**](https://github.com/devlucasfs/norn) | Precompiler, a library that Carla runs on each file: `@define`, `@match`, `@for`, `@if` |
| [**Eva**](https://github.com/carla-repos/eva) | Configuration language of `target.eva` |
| [**Samar**](https://github.com/devlucasfs/samar) | Build orchestration, through the `Sake` file |

> [!NOTE]
> The supported architectures and operating systems are defined by Morgana, not by Carla. See the [Morgana repository](https://github.com/devlucasfs/morgana) for the list.

## Known limitations

These are current gaps in the alpha, not design decisions:

- **Concepts** only accept values that fit in a machine word, and a function can't have two parameters with the same concept.
- **Inclusive ranges** (`0..=9`) are rejected by the precompiler. Use `0..10`.
- **`let p := T { ... };`** with a tuple needs a group: `let p := .(T { ... });`. Arrays don't.
- **Arrays inside tuples** (`|.[int; 2], int|`) can be measured, but not built.
- **`@field(&p, ...)`** only works for the first member. Keep the pointer in a variable, or receive it as a parameter.
- **Tuple types written inline in a builtin**, as in `@sizeof(|int, byte|)`, are split at the comma. Name the type with `using` first.
- **Bit slices** (`reg[mem, 0x2000, 32, 0..3]`) are only set with `=` and a binary literal (`= 0b01`), and read with `.*`.
- **Comparisons inside a returned tuple** (`x, x > 2`) fail to build. Return `true` / `false` from an `if` instead.
- **Floating point** works on x86_64 and through LLVM, not on AVR or Xtensa. `float16` needs a processor with F16C. Concepts don't accept floats yet, and there is no math library: declare the functions of the C one with `extern` and build with `-l shared:m`.
- **Numbers of more than 64 bits** are passed by reference, so they can't be arguments of a C function. On Windows they haven't been tested yet.
- **`half` and `float16`**, like `short` and `int16`, are different names to the compiler: going from one to the other needs `as`.
- **Circular imports** work with `..@import`, but not between files that import each other with a name.
- **Short global names** such as `c` or `i` can clash with local variables of the standard library.

## License

See [LICENSE](./LICENSE).
