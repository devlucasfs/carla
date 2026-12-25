"""`regex` against Python's `re`: patterns by hand, and random ones on random texts."""
import random, re
from texts import quote

FIXED = [
    (r"(\d+)-(\d+)", ["ab 12-345 z 9-9", "12-", "", "1-2\n3-4"]), (r"^a|b$", ["ab", "ba", "a\nb", ""]),
    (r"(?m)^\w+$", ["one\ntwo three\nfour", "\n\n", "a"]), (r"(?i)HeLLo [a-c]", ["say hello B, HELLO c", "hello d"]),
    (r"a{2,3}", ["a aa aaa aaaa aaaaaaa"]), (r"a{2,3}?", ["a aa aaa aaaa"]), (r"(ab){2}c", ["ababc abc ababab"]), (r"x{0}y", ["xxy y"]),
    (r"a{0,2}b", ["b ab aab aaab"]), (r"(?:a|ab)(c|bcd)(d*)", ["abcd acdd"]), (r"\bcat\b", ["cat concat cat's cats a cat"]),
    (r"\Bat", ["at cat hat at"]), (r".", ["aé☕😀\nz"]), (r"[^a]", ["aé☕a"]), (r"[áéí]+", ["cáéfé í"]), (r"caf[eé]", ["cafe café caf"]),
    (r"é+", ["éé e é"]), (r"\D+", ["12ab34é"]), (r"[\w.]+@[\w.]+\.\w+", ["to a.b@c.com, x@y and me@site.org."]),
    (r"a*", ["", "aab", "baac"]), (r"(a+)(b+)?", ["ab a bb aabb"]), (r"[]a]+", ["]a]b"]), (r"[a-]+", ["a-b-"]), (r"[\]\\]+", ["a]\\b"]),
    (r"\x41\t", ["A\tB"]), (r"<.+?>", ["<a><b> <"]), (r"<.+>", ["<a><b> <"]), (r"foo|foobar", ["foobar"]), (r"(a|b)+c", ["ababc", "ab"]),
    (r"[ab]*a[ab]{11}c", ["".join(random.Random(3).choice("ab") for _ in range(6000)) + "abbbbbbbbbbbc"]),
    (r"needle", ["hay" * 50 + "needle" + "hay" * 3 + "needleneedle"]), (r"(x+x+)+y", ["x" * 2000]), (r"", ["ab"]), (r"\.\*", ["a.*b"]),
    (r"((a)|(b))c", ["ac bc"]), (r"(\w+)\s(\w+)", ["hello big world"]),
]
BAD = ["a(b", "a)", "*a", "[a", "a{3,2}", r"\q", "a**", "(?<x)", "[b-a]", "a{", r"\x4", "+"]


def make(rnd, depth=0):
    """A pattern, and if it can be empty (one that can isn't repeated: there Perl and automata differ)."""
    kind = rnd.random()
    if depth > 3 or kind < .45:
        return rnd.choice(["a", "b", "c", "ab", "[ab]", "[^a]", ".", r"\w", r"\s", "é", "[bc]"]), False
    if kind < .62:
        a, b = make(rnd, depth + 1), make(rnd, depth + 1)
        return f"({'' if rnd.random() < .6 else '?:'}{a[0]}|{b[0]})", a[1] or b[1]
    if kind < .82:
        a, empty = make(rnd, depth + 1)
        if empty: return a, empty
        q = rnd.choice(["*", "+", "?", "{2}", "{1,3}", "{0,2}", "{2,}"])
        return f"({a}){q}" + rnd.choice(["", "", "?"]), q[0] in "*?" or q == "{0,2}"
    parts = [make(rnd, depth + 1) for _ in range(rnd.randint(2, 3))]
    return "".join(p for p, _ in parts), all(e for _, e in parts)


def python(pattern):
    if pattern == "(x+x+)+y": pattern = "(xx+)y"      # the same, but Python would take forever
    lines = pattern.startswith("(?m)")
    return re.compile(pattern if lines else re.sub(r"(?<!\\)\$", r"\\Z", pattern), re.ASCII)


def finds(p, text):
    out, at = [], 0
    while at <= len(text) and (m := p.search(text, at)):
        out.append(m)
        at = m.end() + (m.end() == m.start())
    return out


def main():
    rnd = random.Random(5)
    cases = list(FIXED)
    for _ in range(170):
        p = make(rnd)[0]
        if rnd.random() < .15: p = "^" + p
        if rnd.random() < .15: p += "$"
        cases.append((p, ["".join(rnd.choice("aaabbbcé \n") for _ in range(rnd.randint(0, 24))) for _ in range(4)]))
    body, want = [], []
    for pattern, texts in cases:
        p = python(pattern)
        body.append(f"    re = regex.init({quote(pattern)});")
        for t in texts:
            body.append(f"    check(out, &re, {quote(pattern)}::view(), {quote(t)}::view());")
            found = finds(p, t)
            want.append(f"{pattern} {int(bool(found))} {int(p.fullmatch(t) is not None)} {len(found)}")
            last, new = 0, ""
            for m in found:
                want.append(f"{len(t[:m.start()].encode())}<{m.group()}>" + "".join(f"({g})" if g is not None else "-" for g in m.groups()))
                new += t[last:m.start()] + "[" + m.group() + "$]"
                last = m.end()
            want.append(new + t[last:])
        body.append("    re.deinit();")
    for p in BAD:
        body.append(f"    bad(out, {quote(p)}::view());")
        want.append(f"{p}: wrong")
    return CODE + "\n".join(body) + "\n    out.deinit();\n    0\n}\n", "\n".join(want) + "\n"


CODE = """const io := @import("stdio");
..@import("regex");
void check = fn(io.out_buff out, regex* re, string name, string text) {
    let found := text;
    io.printf(out, "% % % %\\n", name, re.*.matches(text), re.*.matches_all(text), re.*.count_of(text));
    let it := re.*.find_all(text);
    while it.next(&found) {
        io.printf(out, "%<%>", re.*.start(), found);
        let i := 1;
        while i <= re.*.groups() {
            if re.*.has_group(i) { io.printf(out, "(%)", re.*.group(i)); } else { io.printf(out, "%", "-"); }
            i++;
        }
        io.println(out, "");
    }
    let new := re.*.replaced(text, "[$0$$]");
    io.printf(out, "%\\n", new); new.deinit();
}
void bad = fn(io.out_buff out, string pattern) {
    let re := regex.init(pattern);
    if re.ok() || re.matches("a") || re.matches_all("") { io.printf(out, "%: accepted\\n", pattern); }
    else { io.printf(out, "%: wrong\\n", pattern); }
    re.deinit();
}
@_start
int main = fn() {
    let out := io.out_buff.init(65536, false);
    let re := regex.init("");
"""
