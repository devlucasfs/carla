"""Imports: one copy of each file however it is imported, and files that declare the same names."""

F1, F2 = "int f = fn() { 1 }\n", "int f = fn() { 2 }\n"

FILES = {
    # with a name and without one, here and in `b`
    "a": F1 + """using pair = |int, int|;
our const seven := 7;
int over = fn(int x) { 1 }
int over = fn(c_strz x) { 2 }
int first = fn(pair p) { let q := &p; q->0.* }
namespace inner { int g = fn() { 5 } }
int from_a = fn() { f() }
""",
    "b": 'const a := @import("./a.crl");\nint from_b = fn() { a.f() + a.inner.g() + a.seven }\n',
    # the names of `a` again, with something else in them
    "c": F2 + """using pair = |int, int, int|;
extend pair { int last = fn(self) { self->2.* } }
int over = fn(int x) { 3 }
int from_c = fn() { let p := pair { 1, 2, 9 }; f() * 100 + p.last() * 10 + over(1) }
""",
    # each one sees what it imports
    "d": '..@import("./c.crl");\nint from_d = fn() { f() }\n',
    # they import each other, and call what is below
    "e": '..@import("./g.crl");\nint low = fn() { 4 }\nint from_e = fn() { up() + 1 }\n',
    "g": '..@import("./e.crl");\nint up = fn() { low() }\n',
    # concepts with the same name, that ask for other things
    "h": """concept Sized = T where (int) T.wide();
extend Sized for int { int wide = fn(self) { 32 } }
int ask = fn<T: Sized>(T x) { x.wide() }
int from_h = fn() { ask(3) }
""",
    "i": """concept Sized = T where (int) T.tall();
extend Sized for int { int tall = fn(self) { 64 } }
int ask = fn<T: Sized>(T x) { x.tall() }
int from_i = fn() { ask(3) }
""",
    "main": """..@import("basic");
const io := @import("stdio");
..@import("./a.crl");
const again := @import("./a.crl");
const s := @import("strings");
..@import("strings");
const b := @import("./b.crl");
..@import("./c.crl");
const c := @import("./c.crl");
..@import("./d.crl");
..@import("./e.crl");
const h := @import("./h.crl");
const i := @import("./i.crl");
int f = fn() { 3 }

@_start
int main = fn() {
    io.printf("% % % %\\n", f(), again.f(), c.f(), from_a());
    let p := again.pair { 6, 0 };
    io.printf("% % %\\n", again.first(p), seven, again.seven);
    io.printf("% % %\\n", again.over(1), again.over("x"), c.over(1));
    io.printf("% % %\\n", b.from_b(), from_c(), from_d());
    io.printf("% % %\\n", from_e(), again.inner.g(), inner.g());
    io.printf("% %\\n", h.from_h(), i.from_i());
    io.printf("% %\\n", strcmp_z("d", "a"), s.strcmp_z("d", "a"));
    0
}
""",
}

WANT = "3 1 2 1\n6 7 7\n1 2 3\n13 293 2\n5 5 5\n32 64\n3 3\n"


def main():
    return FILES, WANT
