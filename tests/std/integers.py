"""Every method of `numbers`, on every integer type, against Python."""
import math, random

BITS = dict(int=64, uint=64, char=8, byte=8, ibyte=8, ubyte=8, short=16, ishort=16, ushort=16, word=32, iword=32,
            uword=32, long=64, ilong=64, ulong=64, **{f"{u}int{n}": n for u in ("", "u") for n in (8, 16, 32, 64)})
UNSIGNED = {"uint", "uint8", "uint16", "uint32", "uint64", "ubyte", "char", "ushort", "uword", "ulong"}
TWO = ("min max gcd lcm compare equals abs_diff add_capped sub_capped "
       "add_checked sub_checked mul_checked div_ceil").split()
ONE = ("abs_ sign_ sqrt log2 log10 digits count_ones count_zeros leading_zeros trailing_zeros swap_bytes reverse_bits "
       "rl rr pow bit set_bit clear_bit flip_bit to_hex to_binary to_base is_even is_odd pow2 npow2 clamp").split()


class Type:
    def __init__(self, name):
        self.name, self.n, self.s = name, BITS[name], name not in UNSIGNED
        self.lo = -(1 << self.n - 1) if self.s else 0
        self.hi = self.lo + (1 << self.n) - 1

    def wrap(self, v):
        v &= (1 << self.n) - 1
        return v - (1 << self.n) if self.s and v >> self.n - 1 else v

    def bits(self, v):
        return v & (1 << self.n) - 1

    def two(self, f, a, b):
        cap = lambda v: max(self.lo, min(self.hi, v))
        checked = lambda v: (self.wrap(v), int(self.lo <= v <= self.hi))
        if f == "gcd": return self.wrap(math.gcd(a, b))
        if f == "lcm":
            if not a or not b: return 0
            g = self.wrap(math.gcd(a, b)); q = abs(a) // abs(g) * (1 if (a < 0) == (g < 0) else -1)
            v = self.wrap(self.wrap(q) * b)
            return self.wrap(-v) if v < 0 else v
        if f == "div_ceil": return None if b == 0 or (a == self.lo and b == -1) else -(-a // b)
        return {"min": min(a, b), "max": max(a, b), "compare": (a > b) - (a < b), "equals": int(a == b),
                "abs_diff": abs(a - b), "add_capped": cap(a + b), "sub_capped": cap(a - b),
                "add_checked": checked(a + b), "sub_checked": checked(a - b), "mul_checked": checked(a * b)}[f]

    def one(self, f, a, k):
        b, n, w = self.bits(a), self.n, self.wrap
        digits = lambda v, base: (digits(v // base, base) if v >= base else "") + "0123456789abcdefghijklmnopqrstuvwxyz"[v % base]
        rot = lambda s: w(b << s % n | b >> (n - s % n) % n) if s % n else a
        return {
            "abs_": lambda: w(abs(a)), "sign_": lambda: (a > 0) - (a < 0),
            "sqrt": lambda: math.isqrt(a) if a > 0 else 0, "log2": lambda: a.bit_length() - 1 if a > 0 else 0,
            "log10": lambda: len(str(a)) - 1 if a > 0 else 0, "digits": lambda: len(str(abs(a))),
            "count_ones": lambda: b.bit_count(), "count_zeros": lambda: n - b.bit_count(),
            "leading_zeros": lambda: n - b.bit_length(), "trailing_zeros": lambda: (b & -b).bit_length() - 1 if b else n,
            "swap_bytes": lambda: w(int.from_bytes(b.to_bytes(n // 8, "little"), "big")),
            "reverse_bits": lambda: w(int(f"{b:0{n}b}"[::-1], 2)), "rl": lambda: rot(k), "rr": lambda: rot(n - k % n),
            "pow": lambda: w(a ** (k % 6)), "bit": lambda: b >> k % n & 1, "set_bit": lambda: w(b | 1 << k % n),
            "clear_bit": lambda: w(b & ~(1 << k % n)), "flip_bit": lambda: w(b ^ 1 << k % n),
            "to_hex": lambda: f"{b:0{n // 4}x}", "to_binary": lambda: f"{b:0{n}b}",
            "to_base": lambda: ("-" if a < 0 else "") + digits(abs(a), k % 35 + 2),
            "is_even": lambda: int(a % 2 == 0), "is_odd": lambda: a % 2,
            "pow2": lambda: int(a > 0 and a & a - 1 == 0),
            "npow2": lambda: (1 if a < 2 else w(1 << (a - 1).bit_length())), "clamp": lambda: max(3, min(9, a)),
        }[f]()


def main():
    random.seed(7)
    code = ['const io := @import("stdio");\n..@import("numbers");\n']
    body, want = [], []
    call = {"rl": "rotate_left(k)", "rr": "rotate_right(k)", "pow": "pow(k % 6)", "to_base": "to_base(k % 35 + 2)",
            "pow2": "is_power_of_two()", "npow2": "next_power_of_two()", "clamp": "clamp(3, 9)", "abs_": "abs()", "sign_": "sign()"}
    for name in BITS:
        t = Type(name)
        a = [t.lo, t.lo, t.hi, t.hi, 0, 1] + [t.wrap(random.getrandbits(random.randint(1, t.n))) for _ in range(12)]
        b = [t.hi, t.lo, 1, t.hi, 5, 0] + [t.wrap(random.getrandbits(random.randint(1, t.n))) for _ in range(12)]
        a += [t.wrap(-3), 6, 7]; b += [t.wrap(-1), t.wrap(-4), 3]
        if t.s: a.append(t.lo); b.append(-1)
        items = lambda v: ", ".join(f"{x} as {name}" if x < 1 << 63 else f"0x{x:x} as {name}" for x in v)
        lines = [f"    let av := .[{name}; {len(a)}] {{ {items(a)} }};", f"    let bv := .[{name}; {len(b)}] {{ {items(b)} }};",
                 f"    for let i : 0..{len(a)} {{", f"        let a := av[i]; let b := bv[i]; let k := i * 7 + 1;"]
        rows = [[] for _ in a]
        for f in TWO:
            if f == "div_ceil":
                lines.append(f'        if b != 0 && a.bit(0) == a.bit(0) {{ ' + (f"if a != {name}.lowest() || b != -1 {{ " if t.s else "{ ") + 'io.printf(out, "% ", a.div_ceil(b)); } }')
            elif f.endswith("checked"):
                lines.append(f'        if let v, ok := a.{f}(b); true {{ io.printf(out, "% % ", v, ok); }}')
            else:
                lines.append(f'        io.printf(out, "% ", a.{f}(b));')
            for r, x, y in zip(rows, a, b):
                v = t.two(f, x, y)
                if v is not None: r.extend(v if isinstance(v, tuple) else [v])
        for f in ONE:
            if f in ("abs_", "sign_") and not t.s or f in ("pow2", "npow2") and t.s: continue
            c = call.get(f, f + (f"(k % {t.n})" if "bit" in f and f != "reverse_bits" else "()"))
            text = f.startswith("to_")
            lines.append(f'        {{ let r := a.{c}; io.printf(out, "% ", r); {"r.deinit(); " if text else ""}}}')
            for i, (r, x) in enumerate(zip(rows, a)): r.append(t.one(f, x, i * 7 + 1))
        lines.append('        io.println(out, "");\n    }')
        code.append(f"void test_{name} = fn(byte* out) {{\n" + "\n".join(lines) + "\n}\n")
        body.append(f"    test_{name}(out);")
        want += [f"{name} " * 0 + " ".join(map(str, r)) + " " for r in rows]
    code.append("@_start\nint main = fn() {\n    let out := out_buff.init(65536, false);\n" + "\n".join(body) + "\n    out.deinit();\n    0\n}\n")
    return "".join(code).replace("(byte* out)", "(io.out_buff out)").replace("out_buff.init", "io.out_buff.init", 1), "\n".join(want) + "\n"
