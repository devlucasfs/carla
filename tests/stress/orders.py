"""70 programs for the orders of `atomic!`: 22 where the threads try to see something that the orders forbid, and
24 algorithms, each one in two sizes. In all of them `a`, `b`, `c` and `d` are numbers of all the threads, `v` is
an array of all of them, `me` is which thread this one is, and `rest` waits a bit."""

HEAD = '''using state = |int, int, int, int, int*, int|;
void rest = fn(int n) { if n > 100 { thread_yield(); } else { atomic! pause(); } }
void meet = fn(int* p, int all) {
    let r := atomic! add(p, 1, .acq_rel) / all; let n := 0;
    while atomic! load(p, .acquire) / all == r { rest(n); n++; }
}
'''
WORK = '''void work = fn(state* s) {
    let a := s->0; let b := s->1; let c := s->2; let d := s->3; let v := s->4.*; let me := atomic! add(s->5, 1, .monotonic); let i := 0; let n := 0;
'''


def start(threads, end):
    return f'''}}
@_start
int main = fn() {{
    let s := room(64) as state*; s->4.* = room(80000) as int*; let v := s->4.*; together(::work, s, {threads});
    {end}
    0
}}
'''


def st(p, x, o): return f"atomic! store({p}, {x}, .{o});"
def ld(r, p, o): return f"v[{r}] = atomic! load({p}, .{o});"


M, A, R, AR, S = "monotonic", "acquire", "release", "acq_rel", "seq_cst"
F = lambda o: f"atomic! fence(.{o});"
# name: (what each thread does, what can't be seen)
LITMUS = {
    "message":             ([st("a", 1, M) + st("b", 1, R), ld(0, "b", A) + ld(1, "a", M)], "v[0] == 1 && v[1] == 0"),
    "message_fences":      ([st("a", 1, M) + F(R) + st("b", 1, M), ld(0, "b", M) + F(A) + ld(1, "a", M)], "v[0] == 1 && v[1] == 0"),
    "message_swap":        ([st("a", 1, M) + "let _x := atomic! swap(b, 1, .release);", "v[0] = atomic! add(b, 0, .acquire);" + ld(1, "a", M)], "v[0] == 1 && v[1] == 0"),
    "message_cas":         ([st("a", 1, M) + "let _x := atomic! cas(b, 0, 1, .release);", "v[0] = atomic! cas(b, 7, 8, .acquire);" + ld(1, "a", M)], "v[0] == 1 && v[1] == 0"),
    "message_plain":       (["a.* = 1; " + st("b", 1, R), ld(0, "b", A) + "v[1] = 1; if v[0] == 1 { v[1] = a.*; }"], "v[0] == 1 && v[1] == 0"),
    "message_through_add": ([st("a", 1, M) + st("b", 1, R), "let _x := atomic! add(b, 1, .monotonic);", ld(0, "b", A) + ld(1, "a", M)], "v[0] == 2 && v[1] == 0"),
    "two_stores":          ([st("a", 1, S) + ld(0, "b", S), st("b", 1, S) + ld(1, "a", S)], "v[0] == 0 && v[1] == 0"),
    "two_stores_fences":   ([st("a", 1, M) + F(S) + ld(0, "b", M), st("b", 1, M) + F(S) + ld(1, "a", M)], "v[0] == 0 && v[1] == 0"),
    "two_stores_swap":     (["let _x := atomic! swap(a, 1, .seq_cst);" + ld(0, "b", S), "let _y := atomic! swap(b, 1, .seq_cst);" + ld(1, "a", S)], "v[0] == 0 && v[1] == 0"),
    "two_stores_mixed":    ([st("a", 1, S) + ld(0, "b", S), "let _y := atomic! add(b, 1, .monotonic);" + F(S) + ld(1, "a", M) + ld(2, "a", S)], "v[0] == 0 && v[2] == 0"),
    "loads_first_acquire": ([ld(0, "a", A) + st("b", 1, M), ld(1, "b", A) + st("a", 1, M)], "v[0] == 1 && v[1] == 1"),
    "loads_first_release": ([ld(0, "a", M) + st("b", 1, R), ld(1, "b", M) + st("a", 1, R)], "v[0] == 1 && v[1] == 1"),
    "loads_first_fences":  ([ld(0, "a", M) + F(AR) + st("b", 1, M), ld(1, "b", M) + F(AR) + st("a", 1, M)], "v[0] == 1 && v[1] == 1"),
    "store_after_message": ([st("a", 2, M) + st("b", 1, R), ld(0, "b", A) + st("a", 1, M)], "v[0] == 1 && a.* == 2"),
    "told_by_another":     ([st("a", 1, M), ld(0, "a", A) + st("b", 1, R), ld(1, "b", A) + ld(2, "a", M)], "v[0] == 1 && v[1] == 1 && v[2] == 0"),
    "told_with_fences":    ([st("a", 1, M), ld(0, "a", M) + F(AR) + st("b", 1, M), ld(1, "b", M) + F(A) + ld(2, "a", M)], "v[0] == 1 && v[1] == 1 && v[2] == 0"),
    "chain":               ([st("a", 1, M) + st("b", 1, R), ld(0, "b", A) + st("c", 1, R), ld(1, "c", A) + ld(2, "a", M)], "v[0] == 1 && v[1] == 1 && v[2] == 0"),
    "who_was_first":       ([st("a", 1, S), st("b", 1, S), ld(0, "a", S) + ld(1, "b", S), ld(2, "b", S) + ld(3, "a", S)], "v[0] == 1 && v[1] == 0 && v[2] == 1 && v[3] == 0"),
    "never_goes_back":     ([st("a", 1, M) + st("a", 2, M), ld(0, "a", M) + ld(1, "a", M) + ld(2, "a", M)], "v[0] > v[1] || v[1] > v[2]"),
    "last_one_stays":      ([st("a", 1, M) + st("a", 2, M) + st("a", 3, M), ld(0, "a", M)], "a.* != 3"),
    "never_the_same":      (["v[0] = atomic! add(a, 1, .monotonic);", "v[1] = atomic! add(a, 1, .monotonic);", "v[2] = atomic! add(a, 1, .monotonic);"], "v[0] == v[1] || v[1] == v[2] || v[0] == v[2] || a.* != 3"),
    "crossed_stores":      ([st("a", 1, S) + st("b", 2, S), st("b", 1, S) + st("a", 2, S)], "a.* == 1 && b.* == 1"),
}


def litmus(name):
    threads, bad = LITMUS[name]; n = len(threads); turns = 3000 if n == 2 else 700
    code = HEAD + WORK + f"    while i < {turns} {{\n        meet(d, {n});\n"
    code += "".join(f"        if me == {k} {{ {t} }}\n" for k, t in enumerate(threads))
    code += f"        meet(d, {n});\n        if me == 0 {{ if {bad} {{ v[9] = v[9] + 1; }} a.* = 0; b.* = 0; c.* = 0; }}\n        meet(d, {n});\n        i++;\n    }}\n"
    return code + start(n, 'io.printf("% bad %\\n", s->3.*, v[9]);'), f"{turns * 3 * n} bad 0\n"


IN = "c.* += 1; if c.* % 2 == 0 { d.* += 3; } else { d.* -= 1; }"          # only right with one thread at a time
LOCKED = 'io.printf("% %\\n", s->2.*, s->3.*);'
locked = lambda n, k: f"{n*k} {n*k}\n"
# name: ((threads, turns) twice, what is before `work`, `work`, the end, what it prints)
ALGORITHMS = {
    "counters": ((3, 9000), (8, 4000), "", "while i < @K@ { let _x := atomic! add(v + i % 7, i, .monotonic); i++; }",
        'let i := 0; let sum := 0; while i < 7 { sum += v[i]; i++; } io.printf("% %\\n", v[3], sum);', lambda n, k: f"{n*sum(range(3, k, 7))} {n*sum(range(k))}\n"),
    "queue_lock": ((2, 1500), (5, 300), "", '''let id := me + 1; let next := v + id; let waits := v + .(50 + id);
    while i < @K@ {
        atomic! store(next, 0, .monotonic); atomic! store(waits, 1, .monotonic);
        let was := atomic! swap(a, id, .acq_rel);
        if was != 0 { atomic! store(v + was, id, .release); n = 0; while atomic! load(waits, .acquire) == 1 { rest(n); n++; } }
        @IN@
        let after := atomic! load(next, .acquire); let mine := after == 0;
        if mine { mine = atomic! cas(a, id, 0, .release) == id; }
        if !mine { n = 0; while after == 0 { after = atomic! load(next, .acquire); rest(n); n++; } atomic! store(v + .(50 + after), 0, .release); }
        i++;
    }''', LOCKED, locked),
    "lock_of_the_one_before": ((2, 1500), (4, 300), "", '''let id := me + 1;
    while i < @K@ {
        atomic! store(v + id, 1, .monotonic); let was := atomic! swap(a, id, .acq_rel);
        n = 0; while atomic! load(v + was, .acquire) == 1 { rest(n); n++; }
        @IN@
        atomic! store(v + id, 0, .release); id = was; i++;
    }''', LOCKED, locked),
    "two_with_fence": ((2, 3000), (2, 700), "", '''let other := 1 - me;
    while i < @K@ {
        atomic! store(v + me, 1, .monotonic); atomic! store(a, other, .monotonic); atomic! fence(.seq_cst);
        n = 0; while atomic! load(v + other, .acquire) == 1 && atomic! load(a, .acquire) == other { rest(n); n++; }
        @IN@
        atomic! store(v + me, 0, .release); i++;
    }''', LOCKED, locked),
    "readers_and_writers": ((3, 800), (6, 300), "", '''while i < @K@ {
        if .(i + me) % 4 == 0 {
            n = 0; while atomic! cas(a, 0, -1, .acquire) != 0 { rest(n); n++; }
            c.* += 1; d.* += 2; atomic! store(a, 0, .release);
        } else {
            let was := -1; n = 0; let going := true;
            while going { was = atomic! load(a, .monotonic); if was >= 0 { if atomic! cas(a, was, was + 1, .acquire) == was { going = false; } } if going { rest(n); n++; } }
            if d.* != c.* * 2 { let _w := atomic! add(b, 1, .monotonic); }
            let _x := atomic! sub(a, 1, .release);
        }
        i++;
    }''', 'io.printf("% % bad %\\n", s->2.*, s->3.*, s->1.*);', lambda n, k: f"{n*k//4} {n*k//2} bad 0\n"),
    "only_some_inside": ((4, 800), (7, 250), "", '''if me == 0 { let _s := atomic! add(a, 2, .release); }
    while i < @K@ {
        let going := true; n = 0;
        while going { let was := atomic! load(a, .monotonic); if was > 0 { if atomic! cas(a, was, was - 1, .acquire) == was { going = false; } } if going { rest(n); n++; } }
        if atomic! add(b, 1, .acq_rel) > 1 { let _w := atomic! add(c, 1, .monotonic); }
        let _y := atomic! add(d, 1, .monotonic); let _x := atomic! sub(b, 1, .acq_rel); let _z := atomic! add(a, 1, .release); i++;
    }''', 'io.printf("% % bad %\\n", s->0.*, s->3.*, s->2.*);', lambda n, k: f"2 {n*k} bad 0\n"),
    "ring_of_two": ((2, 6000), (2, 1000), "", '''while i < @K@ {
        n = 0;
        if me == 0 { while i - atomic! load(b, .acquire) >= 8 { rest(n); n++; } v[i % 8] = i * 3; i++; atomic! store(a, i, .release); }
        else { while atomic! load(a, .acquire) <= i { rest(n); n++; } c.* += v[i % 8]; if v[i % 8] != i * 3 { d.* += 1; } i++; atomic! store(b, i, .release); }
    }''', 'io.printf("% bad %\\n", s->2.*, s->3.*);', lambda n, k: f"{3*sum(range(k))} bad 0\n"),
    "many_put_one_takes": ((3, 1000), (6, 300), "", '''if me != 0 { while i < @K@ { let at := atomic! add(a, 1, .monotonic); v[at] = at * 5 + 1; atomic! store(v + .(5000 + at), 1, .release); i++; } }
    else { while i < .(@N@ - 1) * @K@ { n = 0; while atomic! load(v + .(5000 + i), .acquire) == 0 { rest(n); n++; } if v[i] != i * 5 + 1 { d.* += 1; } c.* += v[i]; i++; } }''',
        'io.printf("% bad %\\n", s->2.*, s->3.*);', lambda n, k: f"{sum(5*i+1 for i in range((n-1)*k))} bad 0\n"),
    "ring_of_many": ((4, 1500), (6, 400), "", '''let cells := v + 100;
    if me == 0 { while i < 16 { atomic! store(cells + i, i, .monotonic); i++; } atomic! store(c, 1, .release); }
    n = 0; while atomic! load(c, .acquire) == 0 { rest(n); n++; } i = 0;
    while i < @K@ {
        let going := true; let at := 0; n = 0; let mine := i * 2 + me;
        if me % 2 == 0 {
            while going { at = atomic! load(a, .monotonic); if atomic! load(cells + at % 16, .acquire) == at { if atomic! cas(a, at, at + 1, .monotonic) == at { going = false; } } if going { rest(n); n++; } }
            v[at % 16] = mine; atomic! store(cells + at % 16, at + 1, .release); let _p := atomic! add(d, mine, .monotonic);
        } else {
            while going { at = atomic! load(b, .monotonic); if atomic! load(cells + at % 16, .acquire) == at + 1 { if atomic! cas(b, at, at + 1, .monotonic) == at { going = false; } } if going { rest(n); n++; } }
            let got := v[at % 16]; atomic! store(cells + at % 16, at + 16, .release); let _g := atomic! sub(d, got, .monotonic);
        }
        i++;
    }''', 'io.printf("% % left %\\n", s->0.*, s->1.*, s->3.*);', lambda n, k: f"{n//2*k} {n//2*k} left 0\n"),
    "stack": ((3, 1000), (6, 300), "", '''let next := v + 5000;
    while i < @K@ {
        let at := atomic! add(b, 1, .monotonic) + 1; v[at] = at * 2; let top := atomic! load(a, .monotonic); let going := true;
        while going { next[at] = top; let now := atomic! cas(a, top, at, .release); if now == top { going = false; } else { top = now; } }
        i++;
    }
    meet(d, @N@); let more := true;
    while more { let head := atomic! load(a, .acquire); if head == 0 { more = false; } else { if atomic! cas(a, head, next[head], .acquire) == head { let _x := atomic! add(c, v[head], .monotonic); } } }''',
        'io.printf("% %\\n", s->0.*, s->2.*);', lambda n, k: f"0 {n*k*(n*k+1)}\n"),
    "two_halves": ((2, 2500), (4, 800), "", '''if me == 0 {
        while i < @K@ { i++; atomic! store(a, i * 2 - 1, .monotonic); atomic! fence(.release); atomic! store(b, i, .monotonic); atomic! store(c, i * 9, .monotonic); atomic! store(a, i * 2, .release); if i % 40 == 0 { thread_yield(); } }
    } else {
        while i < @K@ {
            let was := atomic! load(a, .acquire); let x := atomic! load(b, .monotonic); let y := atomic! load(c, .monotonic); atomic! fence(.acquire);
            if atomic! load(a, .monotonic) == was && was % 2 == 0 { if y != x * 9 || x * 2 != was { let _w := atomic! add(d, 1, .monotonic); } i = x; } else { thread_yield(); }
        }
    }''', 'io.printf("% % bad %\\n", s->1.*, s->2.*, s->3.*);', lambda n, k: f"{k} {9*k} bad 0\n"),
    "made_once": ((4, 300), (8, 100), '''int get = fn(int* at, int* count) {
    let now := atomic! load(at, .acquire); let n := 0;
    if now == 2 { return at[1]; }
    if atomic! cas(at, 0, 1, .acquire) == 0 { count.* += 1; at[1] = 77; atomic! store(at, 2, .release); return 77; }
    while now != 2 { rest(n); n++; now = atomic! load(at, .acquire); }
    at[1]
}
''', "while i < @K@ { if get(v + i * 2, v + .(5000 + i)) != 77 { let _w := atomic! add(d, 1, .monotonic); } i++; }",
        'let i := 0; let sum := 0; while i < @K@ { sum += v[5000 + i]; i++; } io.printf("% bad %\\n", sum, s->3.*);', lambda n, k: f"{k} bad 0\n"),
    "last_one_cleans": ((4, 400), (7, 150), "", '''while i < @K@ {
        meet(b, @N@); if me == 0 { atomic! store(a, @N@, .monotonic); } meet(b, @N@);
        v[me] = i + me; if atomic! sub(a, 1, .release) == 1 { atomic! fence(.acquire); let k := 0; while k < @N@ { if v[k] != i + k { d.* += 1; } k++; } c.* += 1; }
        i++;
    }''', 'io.printf("% bad %\\n", s->2.*, s->3.*);', lambda n, k: f"{k} bad 0\n"),
    "turn_of_the_gate": ((3, 500), (6, 150), "", '''let side := 0;
    while i < @K@ {
        side = 1 - side; v[me] = i;
        if atomic! add(a, 1, .acq_rel) == @N@ - 1 { let k := 0; while k < @N@ { if v[k] != i { d.* += 1; } k++; } c.* += 1; atomic! store(a, 0, .monotonic); atomic! store(b, side, .release); }
        else { n = 0; while atomic! load(b, .acquire) != side { rest(n); n++; } }
        i++;
    }''', 'io.printf("% bad %\\n", s->2.*, s->3.*);', lambda n, k: f"{k} bad 0\n"),
    "table": ((3, 700), (6, 400), "", '''while i < @K@ {
        let key := .(i * 37 + me * 11) % @K@ + 1; let at := key * 7 % 1021; let going := true;
        while going { let was := atomic! cas(v + at, 0, key, .acq_rel); if was == 0 { let _x := atomic! add(a, 1, .monotonic); let _y := atomic! add(b, key, .monotonic); going = false; } if was == key { going = false; } at = .(at + 1) % 1021; }
        i++;
    }''', 'io.printf("% %\\n", s->0.*, s->1.*);', lambda n, k: f"{k} {k*(k+1)//2}\n"),
    "places_of_bits": ((3, 2000), (8, 500), "", '''while i < @K@ {
        let bit := 1; let got := false; n = 0;
        while !got { let was := atomic! or(a, bit, .acquire); if .(was & bit) == 0 { got = true; } else { bit = bit * 2; if bit == 16 { bit = 1; rest(n); n++; } } }
        if atomic! swap(v + bit, 1, .monotonic) != 0 { let _w := atomic! add(d, 1, .monotonic); }
        v[50 + bit] = v[50 + bit] + 1; atomic! store(v + bit, 0, .monotonic); let _x := atomic! xor(a, bit, .release); i++;
    }''', 'io.printf("% % bad %\\n", s->0.*, v[51] + v[52] + v[54] + v[58], s->3.*);', lambda n, k: f"0 {n*k} bad 0\n"),
    "steal": ((3, 4000), (5, 2500), "", '''let sum := 0; let going := true;
    if me == 0 {
        while i < @K@ {
            let low := atomic! load(b, .monotonic); atomic! store(v + low, i + 1, .monotonic); atomic! fence(.release); atomic! store(b, low + 1, .monotonic); i++;
            if i % 3 == 0 || i == @K@ {
                going = true;
                while going {
                    let at := atomic! load(b, .monotonic) - 1; atomic! store(b, at, .monotonic); atomic! fence(.seq_cst); let top := atomic! load(a, .monotonic);
                    if top > at { atomic! store(b, at + 1, .monotonic); going = false; }
                    else {
                        let got := atomic! load(v + at, .monotonic);
                        if top == at { if atomic! cas(a, top, top + 1, .seq_cst) != top { got = 0; } atomic! store(b, at + 1, .monotonic); going = false; }
                        if got != 0 { sum += got; let _n := atomic! add(d, 1, .monotonic); }
                        if i != @K@ { going = false; }
                    }
                }
            }
        }
    } else {
        while atomic! load(d, .monotonic) < @K@ {
            let first := atomic! load(a, .acquire); atomic! fence(.seq_cst); let last := atomic! load(b, .acquire);
            if first < last { let took := atomic! load(v + first, .monotonic); if atomic! cas(a, first, first + 1, .seq_cst) == first { sum += took; let _m := atomic! add(d, 1, .monotonic); } } else { rest(n); n++; }
        }
    }
    let _x := atomic! add(c, sum, .monotonic);''', 'io.printf("% %\\n", s->3.*, s->2.*);', lambda n, k: f"{k} {k*(k+1)//2}\n"),
    "round_the_table": ((3, 600), (6, 150), "", "while i < @K@ { n = 0; while atomic! load(a, .acquire) % @N@ != me { rest(n); n++; } b.* = b.* * 3 % 1000003 + me; c.* += 1; atomic! store(a, a.* + 1, .release); i++; }",
        'io.printf("% %\\n", s->1.*, s->2.*);', lambda n, k: round_table(n, k)),
    "biggest": ((3, 3000), (8, 800), "", '''while i < @K@ {
        let x := .(i * 7919 + me * 101) % 100003; let was := atomic! load(a, .monotonic);
        while x > was { let now := atomic! cas(a, was, x, .monotonic); if now == was { was = x; } else { was = now; } } i++;
    }''', 'io.printf("%\\n", s->0.*);', lambda n, k: f"{max((i*7919+m*101)%100003 for i in range(k) for m in range(n))}\n"),
    "new_versions": ((2, 2000), (5, 600), "", '''if me == 0 { while i < @K@ { i++; v[i * 2] = i; v[i * 2 + 1] = i * 13; atomic! store(a, i * 2, .release); if i % 30 == 0 { thread_yield(); } } }
    else { while i < @K@ { let at := atomic! load(a, .acquire); if at != 0 { let x := v[at]; if x < i || v[at + 1] != x * 13 { let _w := atomic! add(d, 1, .monotonic); } i = x; } } let _x := atomic! add(c, i, .monotonic); }''',
        'io.printf("% bad %\\n", s->2.*, s->3.*);', lambda n, k: f"{(n-1)*k} bad 0\n"),
    "looks_and_then_takes": ((3, 1000), (6, 300), "", '''while i < @K@ {
        let got := false; n = 0; while !got { if atomic! load(a, .monotonic) == 0 { got = atomic! swap(a, 1, .acquire) == 0; } if !got { rest(n); n++; } }
        @IN@
        atomic! store(a, 0, .release); i++;
    }''', LOCKED, locked),
    "one_wins": ((4, 500), (8, 150), "", '''while i < @K@ {
        meet(b, @N@); let was := atomic! cas(v + i, 0, me + 1, .acq_rel); if was == 0 { let _x := atomic! add(c, 1, .monotonic); was = me + 1; }
        if atomic! load(v + i, .acquire) != was { let _w := atomic! add(d, 1, .monotonic); } i++;
    }''', 'io.printf("% bad %\\n", s->2.*, s->3.*);', lambda n, k: f"{k} bad 0\n"),
    "bakery": ((2, 800), (4, 150), "", '''while i < @K@ {
        atomic! store(v + me, 1); let most := 0; let k := 0; while k < @N@ { let x := atomic! load(v + .(20 + k)); if x > most { most = x; } k++; }
        let mine := most + 1; atomic! store(v + .(20 + me), mine); atomic! store(v + me, 0); k = 0;
        while k < @N@ {
            n = 0; while atomic! load(v + k) != 0 { rest(n); n++; }
            let going := true; while going { let his := atomic! load(v + .(20 + k)); going = his != 0 && .(his < mine || .(his == mine && k < me)); if going { rest(n); n++; } }
            k++;
        }
        @IN@
        atomic! store(v + .(20 + me), 0, .release); i++;
    }''', LOCKED, locked),
    "list_that_grows": ((3, 900), (5, 400), "", '''let next := v + 5000;
    while i < @K@ {
        let at := atomic! add(b, 1, .monotonic) + 1; let top := atomic! load(a, .acquire); let going := true;
        while going { v[at] = v[top] + 1; next[at] = top; let now := atomic! cas(a, top, at, .acq_rel); if now == top { going = false; } else { top = now; } }
        if i % 50 == 0 { let p := atomic! load(a, .acquire); let long := v[p]; let steps := 0; while p != 0 { p = next[p]; steps++; } if steps != long { let _w := atomic! add(d, 1, .monotonic); } }
        i++;
    }''', 'io.printf("% bad %\\n", v[s->0.*], s->3.*);', lambda n, k: f"{n*k} bad 0\n"),
}


def round_table(n, k):
    x = 0
    for i in range(n * k): x = (x * 3 % 1000003 + i % n)
    return f"{x} {n*k}\n"


def algorithm(name, which):
    one, two, before, work, end, want = ALGORITHMS[name]; n, k = (one, two)[which]
    code = HEAD + before + WORK + "    " + work + "\n" + start(n, end)
    return code.replace("@IN@", IN).replace("@N@", str(n)).replace("@K@", str(k)), want(n, k)


def order_programs():
    out = {f"order_{n}": litmus(n) for n in LITMUS}
    for n in ALGORITHMS:
        for w in (0, 1): out[f"order_{n}_{w}"] = algorithm(n, w)
    return out
