"""The methods of `math` against Python's, in units of the last digit. The Carla program gets the right
bits from here, and says only which ones are too far."""
import math, random, struct
from decimal import Decimal, getcontext
from texts import quote

bits = lambda x: struct.unpack("<Q", struct.pack("<d", x))[0]
LIMITS = dict(sqrt=0, floor=0, ceil=0, trunc=0, abs=0, round=0, exp=1, ln=1, log2=1, log10=1, sin=1, cos=1, tan=2, atan=1,
              asin=2, acos=2, sinh=3, cosh=2, tanh=3, cbrt=2, exp2=2, pow=2, atan2=1, hypot=1)
PYTHON = dict(ln=math.log, abs=abs, round=lambda x: math.trunc(x + math.copysign(.5, x)) + 0.0 if abs(x) < 2**51 else x,
              floor=lambda x: float(math.floor(x)), ceil=lambda x: float(math.ceil(x)), trunc=lambda x: float(math.trunc(x)))


def values(f, rnd):
    wide = [rnd.uniform(-1, 1) * 10 ** rnd.randint(-8, 8) for _ in range(120)]
    if f in ("sin", "cos", "tan"): return [rnd.uniform(-1, 1) * 10 ** rnd.randint(-8, 5) for _ in range(150)] + [math.pi, math.pi / 2, 22.0, 355.0, 1e-300]
    if f in ("exp", "sinh", "cosh", "tanh", "exp2"): return [rnd.uniform(-1, 1) * 10 ** rnd.uniform(-8, 2.8) for _ in range(150)] + [0.0, 709.7, -740.0, 1.0]
    if f in ("asin", "acos"): return [rnd.uniform(-1, 1) for _ in range(120)] + [1.0, -1.0, 0.0, 1e-9, 0.9999999]
    if f in ("sqrt", "ln", "log2", "log10"): return [abs(x) * 10 ** rnd.randint(-200, 200) for x in wide] + [1.0, 2.0, 0.5, 1000.0, 1e22, 1024.0, 5e-324, 1e-310, 1.7e308, 0.9999999, 1.0000001]
    return wide + [0.0, 0.5, 1.5, 2.5, -0.5, -2.5, 1e300, 27.0, 4503599627370497.0]


def main():
    rnd = random.Random(9)
    body, tests = [], 0
    for f, limit in LIMITS.items():
        two = f in ("pow", "atan2", "hypot")
        if f == "pow": args = [(abs(rnd.uniform(0, 1) * 10 ** rnd.uniform(-3, 3)), rnd.uniform(-60, 60)) for _ in range(150)] + [(2.0, 0.5), (10.0, 300.0), (1.0000001, 1e8), (-2.0, 31.0), (-2.0, 1000.0), (0.0, 3.0)]
        elif two: args = [(x, y) for x, y in zip(values(f, rnd), values(f, rnd))]
        else: args = [(x,) for x in values(f, rnd)]
        for a in args:
            try: want = PYTHON.get(f, getattr(math, f, None))(*a)
            except (OverflowError, ValueError): continue
            if 0 < abs(want) < 2.3e-308: continue
            words = [bits(x) for x in a] + ([] if two else [0]) + [bits(want)]
            body.append(f'    near(out, "{f}", math_{f}({", ".join(f"w(0x{b:x} as uint64)" for b in words[:len(a)])}), 0x{words[-1]:x} as uint64, {limit}, "{a}");')
            tests += 1
    getcontext().prec = 60
    for _ in range(200):
        n, x = rnd.choice([2, 3, 4, 5, 6, 7, 9, 10, 13, 25, 100, 1001]), 10 ** rnd.uniform(-250, 250)
        if n % 2 and rnd.random() < .4: x = -x
        want = float((Decimal(abs(x)).ln() / n).exp()) * (-1 if x < 0 else 1)
        body.append(f'    near(out, "root", math_root(w(0x{bits(x):x} as uint64), {n}), 0x{bits(want):x} as uint64, 2, "{x} {n}");')
    for v, n in [(3, 5), (10, 4), (7, 7), (2, 30), (12, 9)]:
        body.append(f'    near(out, "root", math_root({v ** n}.0, {n}), 0x{bits(float(v)):x} as uint64, 0, "{v}^{n}");')
    parse = ["0", "1", "-1.5", "3.14159", "1e10", "1.7976931348623157e308", "5e-324", "2.2250738585072014e-308", "0.1", "123456789012345678901234567890",
             "9007199254740993", "1e-400", "-0.0", "4.9406564584124654e-324", "1E5", "2.5e-3"] + [repr(rnd.uniform(-1, 1) * 10 ** rnd.randint(-300, 300)) for _ in range(120)] + [repr(round(rnd.uniform(-1e6, 1e6), 3)) for _ in range(60)]
    for t in parse: body.append(f"    parses(out, {quote(t)}, 0x{bits(float(t)):x} as uint64, true);")
    for t in ("", "abc", "1.2.3", "1.", ".5", "1e", "--1", "1 ", "-"): body.append(f"    parses(out, {quote(t)}, 0 as uint64, false);")
    size, funcs, calls = 220, [], []
    for i in range(0, len(body), size):
        funcs.append(f"void part{i} = fn(io.out_buff out) {{\n" + "\n".join(body[i:i + size]) + "\n}")
        calls.append(f"    part{i}(out);")
    code = """const io := @import("stdio");
..@import("math");
..@import("numbers");
float64 w = fn(uint64 v) { math_from(v) }
void near = fn(io.out_buff out, c_strz name, float64 got, uint64 want, int limit, c_strz args) {
    let far := math_bits(got)::abs_diff(want) as int;
    if got == math_from(want) { far = 0; }
    if far > limit { io.printf(out, "%% %%: %% digits away, %%\\n", name, args, far, got); }
}
void parses = fn(io.out_buff out, c_strz t, uint64 want, bool good) {
    if var v, ok := t.to_float(); false {}
    if ok != good || good && math_bits(v) != want { io.printf(out, "to_float %%: %% %%\\n", t, v, ok); }
}
%s
@_start
int main = fn() {
    let out := io.out_buff.init(4096, false);
%s
    let f := 2.0 as float32; let zero := 0.0;
    io.printf(out, "%%|%%|%%|%%|%%\\n", f.sqrt(), 2.0::min(3.0), 7.9::clamp(0.0, 5.0), 180.0::to_radians(), .(0.0 / zero)::is_nan());
    io.printf(out, "%%|%%|%%|%%\\n", 0.0::exp(), PI::sin()::abs() < 1.0e-15, 2.0::pow(10.0), -2.5::round());
    out.deinit();
    0
}
""" % ("\n".join(funcs), "\n".join(calls))
    return code, "1.4142135|2.0|5.0|3.141592653589793|1\n1.0|1|1024.0|-3.0\n"
