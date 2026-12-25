"""Every method of `text`, on the three kinds of text and with arguments of each kind, against Python."""
import random, re

KINDS = ("string", "heap_string", "c_strz")
SPACE = " \t\n\r"


def quote(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t").replace("\r", "\\r") + '"'


def number(s, base):
    """What to_uint gives, or None."""
    if not s or s[0] == "_": return None
    v = 0
    for c in s:
        if c == "_": continue
        d = "0123456789abcdefghijklmnopqrstuvwxyz".find(c.lower()) if c.isascii() else -1
        if d < 0 or d >= base: return None
        v = v * base + d
    return v if v < 1 << 64 else None


def signed(s, base):
    minus = s[:1] == "-"
    v = number(s[1:] if s[:1] in ("-", "+") and s else s, base)
    if v is None: return None
    v = -v if minus else v
    return v if -(1 << 63) <= v < 1 << 63 else None


def main():
    random.seed(11)
    pairs = [("", ""), ("", "a"), ("a", ""), ("abc", "abc"), ("  Hello, World \t\n", "World"), ("aaaa", "aa"), ("a,b,,c,", ","),
             ("line one\nline two\r\n\nend\n", "\n"), ("Olá, café ☕ 😀", "é"), ("MiXeD cAsE", "mixed CASE"), ("prefix.name.suffix", "."),
             ("the cat sat on the mat with the hat, and the cat ran away from the big dog", "the "), ("x" * 100 + "needle" + "y" * 40, "needle")]
    for _ in range(14):
        a = "".join(random.choice("ab ,A\n") for _ in range(random.randint(0, 90)))
        i = random.randint(0, len(a)); pairs.append((a, a[i:i + random.randint(1, 4)] or "b"))
    want, body = [], []
    put = lambda *v: want.append("|".join(str(int(x) if isinstance(x, bool) else x) for x in v))
    for n, (a, b) in enumerate(pairs):
        A, B = a.encode(), b.encode()
        d = lambda x: x.decode(errors="replace")
        find = lambda i: i if i >= 0 else len(A)
        body.append(f"    check(out, {quote(a)}::view(), {quote(b)}::view(), {n % 9} as ulong, {n * 5 % 23} as ulong);")
        lo, hi = n % 9, n * 5 % 23
        cut = lambda x, y: d(A[min(x, min(y, len(A))):min(y, len(A))])
        put(len(A), len(a), A.isascii(), True, a == b, (A > B) - (A < B), len(A) == len(B) and A.lower() == B.lower())
        found = find(A.find(B)); count = A.count(B) if B else 0
        put(found, find(A.rfind(B)), B in A, count, A.startswith(B), A.endswith(B))
        put(cut(lo, hi), cut(0, lo), cut(lo, len(A)), d(A[-lo:] if lo else b""), d(A[:max(len(A) - lo, 0)]))
        put(a.strip(SPACE), a.lstrip(SPACE), a.rstrip(SPACE))
        put(d(A.removeprefix(B)), d(A.removesuffix(B)), d(A[:found]), d(A[found + len(B):]))
        parts = A.split(B) if B else [A]
        put("".join(f"<{d(p)}>" for p in parts), len(parts))
        lines = [p[:-1] if p.endswith(b"\r") else p for p in A.split(b"\n")]
        if A.endswith(b"\n") or not A: lines.pop()
        put("".join(f"<{d(p)}>" for p in lines), "".join(f"<{p}>" for p in re.split("[ \t\n\r]+", a.strip(SPACE)) if p))
        put(d(A.upper()), d(A.lower()), a[::-1], d(A * (lo % 4)))
        pad = b"." * max(hi - len(A), 0)
        put(d(pad + A), d(A + pad), d(A + B), d(A.replace(B, b"<->")) if B else a, a)
    code = []
    for i, t in enumerate(KINDS):
        u = KINDS[(i + 1) % 3]
        code.append(f"""
void check_as = fn(io.out_buff out, {t} a, {u} b, ulong lo, ulong hi) {{
    let arrow := {dict(string='"<->"::view()', heap_string='"<->"::copy()', c_strz='"<->"')[u]};
    io.printf(out, "%|%|%|%|%|%|%\\n", a.size(), a.letters(), a.is_ascii(), a.is_utf8(), a.equals(b), a.compare(b), a.equals_ignore_case(b));
    io.printf(out, "%|%|%|%|%|%\\n", a.index_of(b), a.last_index_of(b), a.contains(b), a.count_of(b), a.starts_with(b), a.ends_with(b));
    io.printf(out, "%|%|%|%|%\\n", a.substring(lo, hi), a.take(lo), a.skip(lo), a.take_last(lo), a.skip_last(lo));
    io.printf(out, "%|%|%\\n", a.trimmed(), a.trimmed_start(), a.trimmed_end());
    io.printf(out, "%|%|%|%\\n", a.without_prefix(b), a.without_suffix(b), a.before(b), a.after(b));
    let part := a.view();
    let it := a.split(b); let n := it.count();
    while it.next(&part) {{ io.printf(out, "<%>", part); }}
    io.printf(out, "|%\\n", n);
    it = a.lines(); while it.next(&part) {{ io.printf(out, "<%>", part); }}
    io.printf(out, "|%", "");
    it = a.words(); while it.next(&part) {{ io.printf(out, "<%>", part); }}
    io.printf(out, "%\\n", "");
    let s1 := a.upper(); let s2 := a.lower(); let s3 := a.reversed(); let s4 := a.repeated(lo % 4);
    io.printf(out, "%|%|%|%\\n", s1, s2, s3, s4);
    let r1 := a.pad_start(hi, 46 as byte); let r2 := a.pad_end(hi, 46 as byte);
    let r3 := a.plus(b); let r4 := a.replaced(b, arrow); let r5 := a.copy();
    io.printf(out, "%|%|%|%|%\\n", r1, r2, r3, r4, r5);
    if a.equals(b) && a.hash() != b.hash() {{ io.println(out, "hash"); }}
    s1.deinit(); s2.deinit(); s3.deinit(); s4.deinit(); r1.deinit(); r2.deinit(); r3.deinit(); r4.deinit(); r5.deinit();
}}""")
    block = want[:]
    want = [w for i in range(0, len(block), 9) for _ in KINDS for w in block[i:i + 9]]
    numbers = ["0", "42", "-7", "+9", "", "-", "_1", "1_000_000", "12a", "ff", "FF", "18446744073709551615", "18446744073709551616",
               "9223372036854775807", "9223372036854775808", "-9223372036854775808", "-9223372036854775809", "99999999999999999999999",
               "18446744073709551619", "zz", "1 2"]
    for s in numbers:
        for base in (10, 16, 36, 2):
            body.append(f"    number(out, {quote(s)}::view(), {base});")
            show = lambda v: f"{v or 0} {int(v is not None)}"
            v, w = number(s, base), signed(s, base)
            want.append(f"{s} {base}: {v if v is not None else 'no'} {w if w is not None else 'no'}")
    for raw in ("0x61, 0xC3, 0xA9", "0xC0, 0x80, 0x61", "0xED, 0xA0, 0x80", "0xF4, 0x90, 0x80", "0xE2, 0x82, 0xAC", "0xE2, 0x82, 0x41", "0x61, 0x61, 0xC3"):
        data = bytes(int(x, 16) for x in raw.split(", "))
        try: data.decode(); good = 1
        except UnicodeDecodeError: good = 0
        body.append(f"    {{ let raw := .[uint8; 3] {{ {', '.join(x + ' as uint8' for x in raw.split(', '))} }}; let t := text_at(&raw as byte*, 3 as ulong); io.printf(out, \"%\\n\", t.is_utf8()); }}")
        want.append(str(good))
    want += ["one, two, three", "n=-42, 18446744073709551615 ab!" + "0123456789" * 50, "531"]
    return ('const io := @import("stdio");\n..@import("text");\n..@import("strings");\n' + "".join(code) + """
void check = fn(io.out_buff out, string a, string b, ulong lo, ulong hi) {
    let ha := a.copy(); let hb := b.copy();
    check_as(out, a, hb, lo, hi);
    check_as(out, ha, hb.data() as c_strz, lo, hi);
    check_as(out, ha.data() as c_strz, b, lo, hi);
    ha.deinit(); hb.deinit();
}
void number = fn(io.out_buff out, string s, int base) {
    io.printf(out, "% %: ", s, base);
    if let v, ok := s.to_uint(base); ok { io.printf(out, "% ", v); } else { io.printf(out, "% ", "no"); }
    if let v, ok := s.to_int(base); ok { io.printf(out, "%\\n", v); } else { io.printf(out, "%\\n", "no"); }
}
@_start
int main = fn() {
    let out := io.out_buff.init(65536, false);
""" + "\n".join(body) + """
    let list := .[c_strz; 3] { "one", "two", "three" };
    let all := join(&list as c_strz*, 3 as ulong, ", ");
    io.printf(out, "%\\n", all); all.deinit();
    let b := text_buf.init(1 as ulong);
    b.push("n="); b.push(-42); b.push(", "); let zero := 0 as uint64; b.push(zero - 1); b.push(" ab"); b.push(33 as byte);
    for let i : 0..50 { b.push("0123456789"); }
    let size := b.size();
    let text := b.finish();
    io.printf(out, "%\\n%\\n", text, size); text.deinit();
    out.deinit();
    0
}
""", "\n".join(want) + "\n")
