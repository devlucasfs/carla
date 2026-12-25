"""Programs with threads for `atomic!`, `volatile!`, `panic!` and `nopanic!`, and what each one has to
print, which is calculated here and not by Carla. `all_programs()` gives {name: (code, output, exit)}."""
import itertools, random
from orders import order_programs

PRELUDE = '''const io := @import("stdio");
..@import("threads");
..@import("clock");
uint8* room = fn(int n) { let p := alloc(n as ulong) as uint8*; let i := 0; while i < n { p[i] = 0 as uint8; i++; } p }
using gate = |fn_ref, uint8*, int, int|;                -- they all wait here for the last one, to run at the same time
void begin = fn(gate* g) {
    let here := g->2; let _a := atomic! add(here, 1);
    while atomic! load(here) < g->3.* { thread_yield(); }
    let f := g->0.*; fn f(g->1.*);
}
void together = fn(fn_ref f, generic_ptr arg, int n) {
    let g := room(64) as gate*; g->0.* = f; g->1.* = arg as uint8*; g->3.* = n;
    let t := room(n * 8) as thread*; let i := 0; let j := 0;
    while i < n { let at := t + i; at.* = thread.start(::begin, g); i++; }
    while j < n { let at := t + j; at.*.join(); j++; }
}
'''
INTS = ["int8", "uint8", "int16", "uint16", "int32", "uint32", "int64", "uint64"]
FAMILIES = []


def wrap(v, t):
    bits = int(t.strip("uint")); v &= (1 << bits) - 1
    return v - (1 << bits) if t[0] == "i" and v >> (bits - 1) else v


def family(cases):
    """Registers fn(**case) -> (code, output[, exit]); in the code, @X@ is the value of X."""
    def add(fn): FAMILIES.append((fn.__name__, list(cases), fn)); return fn
    return add


def grid(**axes):
    return [dict(zip(axes, v)) for v in itertools.product(*axes.values())]


def pick(n, **axes):
    """n of the combinations, spread over all of them."""
    g = grid(**axes); return [g[i * len(g) // n] for i in range(min(n, len(g)))]


def main(body): return "@_start\nint main = fn() {\n" + body + "\n    0\n}\n"


# ---------------------------------------------------------------------------------- atomic!: sums

@family([dict(T=t, N=n, D=d) for t, n, d in zip(INTS * 2, [2, 3, 4, 8] * 4, [1, 3, 7, 5, 11, 2, 9, 13, 6, 1, 100, 7, 12345, 99, 1000003, 77])])
def add(T, N, D):
    return '''void work = fn(@T@* p) { let i := 0; while i < 5000 { let _a := atomic! add(p, @D@); i++; } }
''' + main('    let p := room(16) as @T@*; together(::work, p, @N@); io.printf("%\\n", p.*);'), f"{wrap(5000 * N * D, T)}\n"


@family([dict(T=t, N=n) for t, n in zip(INTS, [3, 2, 8, 4, 5, 6, 7, 2])])
def add_and_sub_read(T, N):
    # what was there before is used: the sum of the differences is always D
    return '''void work = fn(@T@* p) {
    let i := 0; let bad := 0;
    while i < 4000 { let a := atomic! add(p, 5); let b := atomic! sub(p, 2); if a == b && false { bad++; } i++; }
}
''' + main('    let p := room(16) as @T@*; let first := atomic! sub(p, 1); let second := atomic! add(p, 1); io.printf("% % ", first, second); together(::work, p, @N@); io.printf("%\\n", p.*);'), f"0 {wrap(-1, T)} {wrap(12000 * N, T)}\n"


@family(pick(6, T=["uint8", "uint16", "uint32", "uint64"], N=[2, 4, 8]))
def bits_or_and(T, N):
    # each thread has one bit: on, off, on again
    return '''using state = |@T@, int|;
void work = fn(state* s) {
    let me := atomic! add(s->1, 1); let bit := 1 as @T@; let k := 0; while k < me { bit = bit * 2; k++; }
    let i := 0;
    while i < 3001 {
        if i % 2 == 0 { let _o := atomic! or(s->0, bit); } else { let _x := atomic! xor(s->0, bit); }
        if (atomic! load(s->0) & bit) == 0 as @T@ { if i % 2 == 0 { io.println("lost a bit"); } }
        i++;
    }
}
'''.replace("(atomic! load(s->0) & bit)", ".(atomic! load(s->0) & bit)") + main('    let s := room(32) as state*; together(::work, s, @N@); let v := s->0; io.printf("% ", v.*); let was := atomic! and(v, 1); io.printf("% %\\n", was, v.*);'), f"{2**N-1} {2**N-1} 1\n"


@family(pick(8, T=INTS, N=[2, 3, 5]))
def swap_keeps_all(T, N):
    # each number that goes in comes out once
    total = sum(range(1, N * 100 + 1))
    return '''using state = |@T@, int, int|;
void work = fn(state* s) {
    let i := 0; let mine := 0;
    while i < 100 { let v := atomic! add(s->1, 1) + 1; let got := atomic! swap(s->0, .(v % 100) as @T@); mine += got as int; mine += .(v - v % 100); i++; }
    let _t := atomic! add(s->2, mine);
}
''' + main('    let s := room(32) as state*; together(::work, s, @N@); io.printf("%\\n", s->2.* + s->0.* as int);'.replace("s->0.* as int", ".(s->0.* as int)")), f"{total}\n"


@family([dict(T=t, N=n, C=c) for t, n, c in zip(INTS, [2, 3, 4, 5, 6, 8, 2, 4], [3, 5, 7, 11, 13, 3, 5, 7])])
def cas_product(T, N, C):
    return '''void work = fn(@T@* p) {
    let i := 0;
    while i < 1000 { let was := atomic! load(p); let going := true; while going { let now := atomic! cas(p, was, was * @C@); if now == was { going = false; } else { was = now; } } i++; }
}
''' + main('    let p := room(16) as @T@*; p.* = 1; together(::work, p, @N@); io.printf("%\\n", p.*);'), f"{wrap(pow(C, 1000 * N, 1 << 64), T)}\n"


@family(pick(6, T=["int16", "int32", "int64", "uint32"], N=[2, 4, 7]))
def cas_max_min(T, N):
    top = N * 500
    lo = 1
    return '''using state = |@T@, @T@, int|;
void most = fn(@T@* p, @T@ v) { let was := atomic! load(p); while was < v { let now := atomic! cas(p, was, v); if now == was { return; } was = now; } }
void least = fn(@T@* p, @T@ v) { let was := atomic! load(p); while was > v { let now := atomic! cas(p, was, v); if now == was { return; } was = now; } }
void work = fn(state* s) { let i := 0; while i < 500 { let v := .(atomic! add(s->2, 1) + 1) as @T@; most(s->0, v); least(s->1, v); i++; } }
''' + main('    let s := room(32) as state*; s->1.* = 9999; together(::work, s, @N@); io.printf("% %\\n", s->0.*, s->1.*);'), f"{top} {lo}\n"


@family(pick(5, N=[2, 3, 4, 6, 8]))
def tickets(N):
    return '''using state = |int, int*|;
void work = fn(state* s) { let v := s->1.*; let i := 0; while i < 2000 { let n := atomic! add(s->0, 1); v[n] += 1; i++; } }
''' + main('''    let s := room(32) as state*; let v := room(@N@ * 16000) as int*; s->1.* = v; together(::work, s, @N@);
    let i := 0; let once := 0; while i < @N@ * 2000 { if v[i] == 1 { once++; } i++; } io.printf("% %\\n", s->0.*, once);'''), f"{N*2000} {N*2000}\n"


# ---------------------------------------------------------------------------------- atomic!: locks

LOCKS = {
    "cas": ("while atomic! cas(l, 0, 1) != 0 { atomic! pause(); thread_yield(); }", "atomic! store(l, 0);"),
    "swap": ("while atomic! swap(l, 1) != 0 { atomic! pause(); thread_yield(); }", "atomic! store(l, 0);"),
    "or": ("while .(atomic! or(l, 1) & 1) != 0 { thread_yield(); }", "let _u := atomic! and(l, 0);"),
    "test": ("while atomic! load(l) != 0 || atomic! swap(l, 1) != 0 { thread_yield(); }", "let _u := atomic! swap(l, 0);"),
    "sub": ("while atomic! add(l, 1) != 0 { let _b := atomic! sub(l, 1); thread_yield(); }", "let _u := atomic! sub(l, 1);"),
}


@family(pick(10, L=list(LOCKS), N=[2, 4]))
def spin_lock(L, N):
    take, give = LOCKS[L]
    return '''using state = |int, int, int|;
void work = fn(state* s) {
    let l := s->0; let i := 0;
    while i < 2000 { ''' + take + ''' s->1.* += 1; if s->1.* % 2 == 0 { s->2.* += 3; } else { s->2.* -= 1; } ''' + give + ''' i++; }
}
''' + main('    let s := room(32) as state*; together(::work, s, @N@); io.printf("% %\\n", s->1.*, s->2.*);'), f"{N*2000} {N*2000}\n"


@family(pick(4, N=[2, 3, 4, 6], T=["int32"]))
def ticket_lock(N, T):
    return '''using state = |@T@, @T@, int|;
void work = fn(state* s) {
    let i := 0;
    while i < 500 { let me := atomic! add(s->0, 1); while atomic! load(s->1) != me { thread_yield(); } s->2.* += 1; let _n := atomic! add(s->1, 1); i++; }
}
''' + main('    let s := room(32) as state*; together(::work, s, @N@); io.printf("% % %\\n", s->0.*, s->1.*, s->2.*);'), f"{N*500} {N*500} {N*500}\n"


PETERSON = '''using state = |int, int, int, int, int|;          -- wants (2), whose turn, the number, ids
void work = fn(state* s) {
    let me := atomic! add(s->4, 1); let wants := s->0; let i := 0;
    while i < 3000 {
        @TAKE@
        s->3.* += 1;
        @GIVE@
        i++;
    }
}
'''


@family([dict(HOW=h, K=k) for h in ("atomic", "volatile") for k in (0, 1, 2)])
def peterson(HOW, K):
    # it only works if a load can't go before the store above it
    other = "1 - me"
    if HOW == "atomic":
        take = "atomic! store(wants + me, 1); atomic! store(s->2, @O@); while atomic! load(wants + .(@O@)) == 1 && atomic! load(s->2) == @O@ { thread_yield(); }"
        give = "atomic! store(wants + me, 0);"
    else:
        take = "let going := true; volatile! { wants[me] = 1; atomic! fence(); s->2.* = @O@; atomic! fence(); while going { going = wants[@O@] == 1 && s->2.* == @O@; if going { thread_yield(); } } } atomic! fence();"
        give = "atomic! fence(); volatile! { wants[me] = 0; }"
    if K == 1: give += " atomic! pause();"
    if K == 2: take = "thread_yield(); " + take
    return PETERSON.replace("@TAKE@", take).replace("@GIVE@", give).replace("@O@", other) + main('    let s := room(64) as state*; together(::work, s, 2); io.printf("%\\n", s->3.*);'), "6000\n"


# ---------------------------------------------------------------------------------- the order

LITMUS = '''using state = |int, int, int, int, int, int, int, int, int|;      -- x, y, answers (4), arrived, bad, ids
void meet = fn(state* s, int all) { let r := atomic! add(s->6, 1) / all; while atomic! load(s->6) / all == r { atomic! pause(); } }
'''


@family([dict(K=k) for k in range(4)])
def store_buffer(K):
    # x = 1; read y  ||  y = 1; read x: the two can't read 0
    put = ["atomic! store(@P@, 1);", "let _w := atomic! swap(@P@, 1);", "@P@.* = 1; atomic! fence();", "volatile! { @P@.* = 1; } atomic! fence();"][K]
    get = ["atomic! load(@P@)", "atomic! load(@P@)", "@P@.*", "atomic! load(@P@)"][K]
    side = lambda a, b, r: put.replace("@P@", a) + f" s->{r}.* = " + get.replace("@P@", b) + ";"
    return LITMUS + '''void work = fn(state* s) {
    let me := atomic! add(s->8, 1); let x := s->0; let y := s->1; let i := 0;
    while i < 1500 {
        meet(s, 2);
        if me == 0 { ''' + side("x", "y", 2) + " } else { " + side("y", "x", 3) + ''' }
        meet(s, 2);
        if me == 0 { if s->2.* == 0 && s->3.* == 0 { s->7.* += 1; } x.* = 0; y.* = 0; }
        i++;
    }
}
''' + main('    let s := room(128) as state*; together(::work, s, 2); io.printf("bad %\\n", s->7.*);'), "bad 0\n"


@family([dict(K=k) for k in range(6)])
def message(K):
    # who sees the flag sees the data
    put = ["d.* = i; atomic! store(f, i);", "d.* = i; let _s := atomic! swap(f, i);", "d.* = i; let _s := atomic! add(f, 1);",
           "d.* = i; atomic! fence(); volatile! { f.* = i; }", "d.* = i; let _s := atomic! cas(f, i - 1, i);", "atomic! store(d, i); atomic! store(f, i);"][K]
    see = ["atomic! load(f)", "atomic! load(f)", "atomic! or(f, 0)", "peek(f)", "atomic! cas(f, -5, -5)", "atomic! add(f, 0)"][K]
    return '''using state = |int, int, int, int, int|;
int peek = fn(int* p) { let v := 0; volatile! { v = p.*; } atomic! fence(); v }
void writes = fn(state* s) { let d := s->0; let f := s->1; let i := 1; while i <= 3000 { ''' + put + ''' while atomic! load(s->2) != i { thread_yield(); } i++; } }
void reads = fn(state* s) {
    let d := s->0; let f := s->1; let i := 1;
    while i <= 3000 { while ''' + see + ''' != i { thread_yield(); } if d.* != i { s->3.* += 1; } atomic! store(s->2, i); i++; }
}
''' + main('    let s := room(64) as state*; let a := thread.start(::writes, s); let b := thread.start(::reads, s); a.join(); b.join(); io.printf("% bad %\\n", s->2.*, s->3.*);'), "3000 bad 0\n"


@family([dict(K=k) for k in range(2)])
def four_threads(K):
    # two write, two read in the opposite order: they agree about who was first
    load = "atomic! load(@)" if K == 0 else "atomic! add(@, 0)"
    l = lambda p: load.replace("@", p)
    return LITMUS + '''void work = fn(state* s) {
    let me := atomic! add(s->8, 1); let x := s->0; let y := s->1; let i := 0;
    while i < 300 {
        meet(s, 4);
        if me == 0 { atomic! store(x, 1); } if me == 1 { atomic! store(y, 1); }
        if me == 2 { s->2.* = ''' + l("x") + "; s->3.* = " + l("y") + "; }\n        if me == 3 { s->4.* = " + l("y") + "; s->5.* = " + l("x") + '''; }
        meet(s, 4);
        if me == 0 { if s->2.* == 1 && s->3.* == 0 && s->4.* == 1 && s->5.* == 0 { s->7.* += 1; } x.* = 0; y.* = 0; }
        meet(s, 4);
        i++;
    }
}
'''.replace("atomic! pause();", "thread_yield();") + main('    let s := room(128) as state*; together(::work, s, 4); io.printf("bad %\\n", s->7.*);'), "bad 0\n"


@family([dict(N=n, P=p) for n, p in ((2, 50), (3, 40), (4, 30), (6, 20))])
def phases(N, P):
    # nobody starts a phase before all of them end the last one
    return '''using state = |int, int, int*, int|;
void work = fn(state* s) {
    let v := s->2.*; let k := 0;
    while k < @P@ {
        let _a := atomic! add(v + k, 1);
        let r := atomic! add(s->0, 1) / @N@; while atomic! load(s->0) / @N@ == r { thread_yield(); }
        if atomic! load(v + k) != @N@ { let _b := atomic! add(s->1, 1); }
        k++;
    }
}
''' + main('    let s := room(64) as state*; s->2.* = room(8000) as int*; together(::work, s, @N@); io.printf("% bad %\\n", s->0.*, s->1.*);'), f"{N*P} bad 0\n"


# ---------------------------------------------------------------------------------- structures

@family([dict(N=n, C=c) for n, c in ((2, 500), (3, 400), (4, 300), (5, 200), (8, 100))])
def stack(N, C):
    # pushes, all at the same time, and then pops, with `cas` of pointers
    return '''using node = |int, node_ptr|;
'''.replace("node_ptr", "uint8*") + '''using state = |node*, int, node*, int, int|;
void push = fn(state* s) {
    let i := 0; let all := s->2.*;
    while i < @C@ {
        let k := atomic! add(s->1, 1); let n := all + k; n->0.* = k + 1; let going := true;
        while going { let top := atomic! load(s->0); n->1.* = top as uint8*; if atomic! cas(s->0, top, n) == top { going = false; } }
        i++;
    }
}
void pop = fn(state* s) {
    let going := true;
    while going {
        let top := atomic! load(s->0);
        if top as uint == 0 as uint { going = false; }
        else { let next := top->1.* as node*; if atomic! cas(s->0, top, next) == top { let _a := atomic! add(s->3, top->0.*); let _b := atomic! add(s->4, 1); } }
    }
}
''' + main('    let s := room(64) as state*; s->2.* = room(@N@ * @C@ * 16) as node*; together(::push, s, @N@); together(::pop, s, @N@); io.printf("% %\\n", s->3.*, s->4.*);'), f"{N*C*(N*C+1)//2} {N*C}\n"


@family(pick(6, T=["uint8", "int16", "uint32", "int64"], R=[1, 2, 16]))
def ring(T, R):
    # one puts, one takes, and nothing but `load` and `store`
    return '''using state = |int, int, @T@*, int64, int|;
void puts = fn(state* s) {
    let v := s->2.*; let i := 0;
    while i < 4000 { while i - atomic! load(s->1) >= @R@ { thread_yield(); } v[i % @R@] = .(i % 100) as @T@; i++; atomic! store(s->0, i); }
}
void takes = fn(state* s) {
    let v := s->2.*; let i := 0; let sum := 0;
    while i < 4000 { while atomic! load(s->0) <= i { thread_yield(); } let got := v[i % @R@] as int; if got != i % 100 { s->4.* += 1; } sum += got; i++; atomic! store(s->1, i); }
    s->3.* = sum as int64;
}
''' + main('    let s := room(64) as state*; s->2.* = room(128) as @T@*; let a := thread.start(::puts, s); let b := thread.start(::takes, s); a.join(); b.join(); io.printf("% bad %\\n", s->3.*, s->4.*);'), "198000 bad 0\n"


@family([dict(N=n) for n in (2, 3, 4, 8)])
def references(N):
    # the last one to leave, and only it, sees 1
    return '''using state = |int, int, int|;
void work = fn(state* s) { let i := 0; while i < 1000 { let _a := atomic! add(s->0, 1); if atomic! sub(s->0, 1) == 1 { let _z := atomic! add(s->2, 1); } i++; } if atomic! sub(s->0, 1) == 1 { let _l := atomic! add(s->1, 1); } }
''' + main('    let s := room(32) as state*; s->0.* = @N@; together(::work, s, @N@); io.printf("% % %\\n", s->0.*, s->1.*, s->2.*);'), "0 1 0\n"


@family(pick(8, T=["int8", "uint8", "int16", "uint16", "int32"], HOW=["atomic", "plain"]))
def neighbours(T, HOW):
    # each thread has its own place, one beside the other: nobody writes over the others
    inc = "let _a := atomic! add(mine, 3);" if HOW == "atomic" else "mine.* += 3;"
    v = wrap(9000, T)
    return '''using state = |int, @T@*|;
void work = fn(state* s) { let v := s->1.*; let mine := v + atomic! add(s->0, 1); let i := 0; while i < 3000 { ''' + inc + ''' i++; } }
''' + main('    let s := room(32) as state*; let v := room(64) as @T@*; s->1.* = v; together(::work, s, 6); let i := 0; while i < 7 { io.printf("% ", v[i]); i++; } io.println("");'), f"{v} " * 6 + "0 \n"


@family([dict(N=n, W=w) for n, w in ((100, 1), (1000, 2), (5000, 4), (20000, 3), (7, 4), (0, 2))])
def parallel_and_workers(N, W):
    return '''void part = fn(int* sum, int from, int to) { let i := from; let mine := 0; while i < to { mine += i * 3; i++; } let _a := atomic! add(sum, mine); }
void job = fn(int* n) { let _a := atomic! add(n, 2); }
''' + main('''    let s := room(16) as int*; parallel(@N@, ::part, s); let n := s + 1;
    let w := workers.init(@W@); let i := 0; while i < 200 { w.run(::job, n); i++; } w.wait(); w.deinit(); io.printf("% %\\n", s.*, n.*);'''), f"{3*N*(N-1)//2} 400\n"


@family([dict(T=t, V=v) for t, v in zip(INTS + ["int64"], [100, 200, 30000, 60000, 2 * 10**9, 4 * 10**9, 9 * 10**18, 18 * 10**18, 5])])
def results(T, V):
    # the value and the sign of what comes back, in another thread
    seq = []; x = wrap(V, T)
    def step(op, v):
        nonlocal x
        old = x; bits = int(T.strip("uint")); m = (1 << bits) - 1
        x = {"add": lambda: x + v, "sub": lambda: x - v, "and": lambda: (x & m) & v, "or": lambda: (x & m) | v, "xor": lambda: (x & m) ^ v, "swap": lambda: v}[op]()
        x = wrap(x, T); seq.append(old)
    ops = [("add", 100), ("sub", 7), ("or", 33), ("xor", 90), ("and", 119), ("sub", 120), ("add", 1), ("swap", 44)]
    for o in ops: step(*o)
    seq.append(x)
    return "void work = fn(@T@* p) {\n" + "".join(f'    let a{i} := atomic! {o}(p, {v}); io.printf("% ", a{i});\n' for i, (o, v) in enumerate(ops)) + '    let c := atomic! cas(p, 44, 9); io.printf("% %\\n", c, atomic! load(p));\n}\n' + main("    let p := room(16) as @T@*; p.* = @V@; together(::work, p, 1);"), " ".join(map(str, seq)) + " 9\n"


@family([dict(K=k) for k in range(3)])
def once_and_channel(K):
    n = [100, 1000, 300][K]; room_ = [1, 8, 64][K]; t = [2, 3, 4][K]
    return f'''CHANNEL(pipe, int)
using state = |once, pipe, int, int|;
void hello = fn() {{ io.println("once"); }}
void takes = fn(state* s) {{ let o := s->0; o.*.run(::hello); let c := s->1; let going := true; while going {{ if let v, ok := c.*.receive(); ok {{ let _a := atomic! add(s->2, v); let _b := atomic! add(s->3, 1); }} else {{ going = false; }} }} }}
void puts = fn(state* s) {{ let c := s->1; let i := 1; while i <= {n} {{ let _r := c.*.send(i); i++; }} c.*.close(); }}
''' + main(f"    let s := room(512) as state*; s->0.* = once.init(); s->1.* = pipe.init({room_}); let p := thread.start(::puts, s); together(::takes, s, {t}); p.join(); io.printf(\"% %\\n\", s->2.*, s->3.*);"), f"once\n{n*(n+1)//2} {n}\n"


# ---------------------------------------------------------------------------------- volatile!

@family(pick(8, T=INTS, HOW=["fn", "block"]))
def wait_flag(T, HOW):
    # another thread changes it: the loop has to read it again
    wait = "void wait = fn(@T@* f) volatile! { while f.* != 7 as @T@ {} }" if HOW == "fn" else "void wait = fn(@T@* f) { let n := 0; volatile! { while f.* != 7 as @T@ { n++; } } }"
    return "using state = |@T@, int|;\n" + wait + '''
void work = fn(state* s) { sleep_ms(2); s->1.* = 55; atomic! fence(); volatile! { s->0.* = 7; } }
''' + main('    let s := room(32) as state*; let t := thread.start(::work, s); wait(s->0); atomic! fence(); io.printf("%\\n", s->1.*); t.join();'), "55\n"


@family(pick(4, T=["int8", "uint16", "int32", "uint64"]))
def wait_local(T):
    # a variable of this function, that another thread has the address of
    return '''void work = fn(@T@* p) { sleep_ms(2); volatile! { p.* = 9; } }
int waits = fn() volatile! { let done := 0 as @T@; let turns := 0; let t := thread.start(::work, &done); while done == 0 as @T@ { turns = 1; } t.join(); .(done as int) * 10 }
void later = fn() { let done := 0 as @T@; let t := thread.start(::work, &done); volatile! { while done != 9 as @T@ {} } t.join(); io.printf("%\\n", done); }
''' + main('    io.printf("% ", waits()); later();'), "90 9\n"


@family(pick(5, T=["uint8", "int16", "uint32", "int64", "uint64"]))
def only_grows(T):
    top = 200 if T == "uint8" else 20000
    return '''using state = |@T@, int|;
void grows = fn(state* s) volatile! { let i := 0; while i < @TOP@ { s->0.* += 1; i++; } }
void looks = fn(state* s) { let last := 0 as @T@; let going := true; volatile! { while going { let v := s->0.*; if v < last { s->1.* = 1; } last = v; if v == @TOP@ as @T@ { going = false; } } } }
'''.replace("@TOP@", str(top)) + main('    let s := room(32) as state*; let b := thread.start(::looks, s); let a := thread.start(::grows, s); a.join(); b.join(); io.printf("% bad %\\n", s->0.*, s->1.*);'), f"{top} bad 0\n"


@family([dict(K=k) for k in range(3)])
def seqlock(K):
    # the two halves are always of the same write
    n = [2000, 500, 1000][K]; readers = [1, 3, 2][K]
    return '''using state = |int, int, int, int, int|;
void writes = fn(state* s) {
    let i := 1;
    while i <= @N@ { volatile! { s->0.* += 1; atomic! fence(); s->1.* = i; s->2.* = i * 7; atomic! fence(); s->0.* += 1; } if i % 50 == 0 { thread_yield(); } i++; }
}
void reads = fn(state* s) {
    let last := 0;
    while last < @N@ {
        volatile! {
            let a := s->0.*; atomic! fence(); let x := s->1.*; let y := s->2.*; atomic! fence(); let b := s->0.*;
            if a == b && a % 2 == 0 { if y != x * 7 || x < last { let _b := atomic! add(s->3, 1); } last = x; } else { thread_yield(); }
        }
    }
}
'''.replace("@N@", str(n)) + main(f'    let s := room(64) as state*; let w := thread.start(::writes, s); together(::reads, s, {readers}); w.join(); io.printf("% % bad %\\n", s->0.*, s->1.*, s->3.*);'), f"{2*n} {n} bad 0\n"


@family([dict(K=k) for k in range(8)])
def volatile_flow(K):
    # the block doesn't change what the code around it does
    body, value = [
        ("let i := 0; while i < 10 { volatile! { p.* += i; if i == 4 { break; } } i++; } r = p.*;", 10),
        ("let i := 0; while i < 10 { i++; volatile! { if i % 2 == 0 { continue; } p.* += i; } } r = p.*;", 25),
        ("volatile! { p.* = 3; volatile! { p.* += 4; } r = p.* * 2; }", 14),
        ("for let i : 0..5 { volatile! { p.* = p.* * 2 + i; } } r = p.*;", 26),
        ("volatile! { let x := 6; let y := &x; y.* += 1; x += 1; p.* = x; r = y.*; }", 8),
        ("volatile! { switch p.* { case 0 : { p.* = 31; } default : { p.* = 1; } } } r = p.*;", 31),
        ("let t := .[int; 4] { 1, 2, 3, 4 }; volatile! { let i := 0; while i < 4 { p.* += t[i] * t[3 - i]; i++; } r = p.*; }", 20),
        ("volatile! { let a := p.*; p.* = 5; let b := p.*; p.* = 6; r = a * 100 + b * 10 + p.*; }", 56),
    ][K]
    n = 4
    return '''using state = |int|;
int calc = fn(int* p) { let r := 0; @B@ r }
void work = fn(int* sum) { let i := 0; while i < 200 { let x := 0; let _a := atomic! add(sum, calc(&x)); i++; } }
'''.replace("@B@", body).replace("using state = |int|;\n", "") + main('    let s := room(16) as int*; together(::work, s, 4); io.printf("%\\n", s.*);'), f"{value*800}\n"


@family(pick(5, T=["int8", "uint16", "uint32", "int64", "uint8"]))
def volatile_copies(T):
    # whole tuples, methods and a value of each size
    return '''using group = |@T@, int, |uint8, int64| |;
extend group { int sum = fn(self) volatile! { let in := self->2; .(self->0.* as int) + self->1.* + .(in->0.* as int) + .(in->1.* as int) } }
group make = fn(int n) { return .(n % 50) as @T@, n, |uint8, int64| { .(n % 9) as uint8, n as int64 }; }
void work = fn(int* total) {
    let g := room(64) as group*; let i := 0;
    while i < 300 { volatile! { g.* = make(i); let copy := g.*; let q := &copy; let _a := atomic! add(total, q.*.sum()); } i++; }
}
''' + main('    let s := room(16) as int*; together(::work, s, 3); io.printf("%\\n", s.*);'), f"{3*sum(i%50+i+i%9+i for i in range(300))}\n"


# ---------------------------------------------------------------------------------- nopanic!

CHECK = 'int check = fn(int v) { if v % 3 == 0 { panic!("three"); } v }\n'


@family([dict(N=n, C=c) for n, c in ((2, 900), (3, 300), (4, 1000), (8, 99), (5, 31))])
def each_its_own(N, C):
    # some fail and some don't, at the same time: nobody sees the panic of the others
    total = sum(v + 1 for v in range(N * C) if v % 3)
    return CHECK + '''using state = |int, int, int|;
int safe = fn(int v) nopanic! { check(v) + 1 }
void work = fn(state* s) { let i := 0; while i < @C@ { let v := atomic! add(s->0, 1); let r := safe(v); if r == 0 { let _f := atomic! add(s->2, 1); } let _a := atomic! add(s->1, r); i++; } }
''' + main('    let s := room(32) as state*; together(::work, s, @N@); io.printf("% %\\n", s->1.*, s->2.*);'), f"{total} {sum(1 for v in range(N*C) if v % 3 == 0)}\n"


@family([dict(D=d, N=n) for d, n in ((1, 4), (5, 2), (20, 4), (100, 3), (400, 2))])
def deep(D, N):
    # a `defer` in each one of the calls, and none is lost
    return '''void leave = fn(int* n) { let _a := atomic! add(n, 1); }
int down = fn(int* n, int left) { defer leave(n); if left == 0 { panic!("the end"); } down(n, left - 1) + 1 }
int safe = fn(int* n) nopanic! { defer leave(n); down(n, @D@) + 5 }
void work = fn(int* n) { let i := 0; while i < 50 { if safe(n) != 0 { io.println("wrong"); } i++; } }
''' + main('    let n := room(16) as int*; together(::work, n, @N@); io.printf("%\\n", n.*);'), f"{N*50*(D+2)}\n"


@family([dict(N=n, M=m) for n, m in ((2, 2), (4, 3), (3, 5), (8, 7), (4, 1))])
def lock_is_given_back(N, M):
    # the `defer` gives the mutex back when it panics
    return '''using state = |mutex, int, int|;
void give = fn(mutex* m) { m.*.unlock(); }
void step = fn(state* s, int i) { let m := s->0; m.*.lock(); defer give(m); s->1.* += 1; if i % @M@ == 0 { panic!("inside of the lock"); } s->2.* += 1; }
void safe = fn(state* s, int i) nopanic! { step(s, i); }
void work = fn(state* s) { let i := 0; while i < 1000 { safe(s, i); i++; } }
''' + main('    let s := room(64) as state*; s->0.* = mutex.init(); together(::work, s, @N@); io.printf("% %\\n", s->1.*, s->2.*);'), f"{N*1000} {N*sum(1 for i in range(1000) if i % M)}\n"


ZERO = [("int8", "-3 as int8", "0", "-3"), ("uint16", "60000 as uint16", "0", "60000"), ("int64", "9000000000 as int64", "0", "9000000000"),
        ("double", "2.5", "0.0", "2.5"), ("float32", "1.5 as float32", "0.0", "1.5"), ("bool", "true", "0", "1"), ("int", "7", "0", "7"), ("uint64", "18000000000000000000 as uint64", "0", "18000000000000000000")]


@family([dict(K=k) for k in range(len(ZERO))])
def zero_of(K):
    t, v, z, s = ZERO[K]
    return CHECK + f'''{t} give = fn(int v) {{ let _c := check(v); {v} }}
{t} safe = fn(int v) nopanic! {{ give(v) }}
void work = fn(int* bad) {{ let i := 0; while i < 600 {{ let r := safe(i); let want := safe(1); if i % 3 == 0 {{ want = safe(3); }} if r != want {{ let _b := atomic! add(bad, 1); }} i++; }} }}
''' + main('    let bad := room(16) as int*; together(::work, bad, 4); io.printf("% % %\\n", safe(1), safe(3), bad.*);'), f"{s} {z} 0\n"


@family([dict(A=a, F=f) for a in (0, 1, 3, 5, 6, 7, 8, 10, 12) for f in (0, 1) if a > 1 or not f])
def many_arguments(A, F):
    # the flag goes after all of the others, in a register or in the stack
    kinds = ["double" if F and i % 2 else ["int", "int8", "uint32", "int64"][i % 4] for i in range(A)]
    params = "".join(f"{k} a{i}, " for i, k in enumerate(kinds)); names = "".join(f"a{i}, " for i in range(A))
    values = "".join((f"{i}.5, " if k == "double" else f"{i + 1} as {k}, ") for i, k in enumerate(kinds))
    total = sum((int(i + .5) if k == "double" else i + 1) * (i + 1) for i, k in enumerate(kinds))
    add_ = " + ".join([f".(a{i} as int) * {i + 1}" for i in range(A)] + ["v"])
    return CHECK + f'''int f = fn({params}int v) {{ let c := check(v); c - v + {add_} }}
int g = fn({params}int v) {{ f({names}v) + 1 }}
int safe = fn({params}int v) nopanic! {{ g({names}v) + 1 }}
void work = fn(int* sum) {{ let i := 0; while i < 300 {{ let _a := atomic! add(sum, safe({values}i)); i++; }} }}
''' + main('    let s := room(16) as int*; together(::work, s, 4); io.printf("%\\n", s.*);'), f"{4*sum(total + i + 2 for i in range(300) if i % 3)}\n"


TUPLES = [("|int, int|", "v, v + 1", ["a", "b"], lambda v: v + v + 1), ("|int8, int64, uint16|", "1 as int8, v as int64, 3 as uint16", ["a", "b", "c"], lambda v: v + 4),
          ("|int, int, int, int, int|", "v, 1, 2, 3, 4", list("abcde"), lambda v: v + 10), ("|uint8, uint8|", "1 as uint8, 2 as uint8", ["a", "b"], lambda v: 3)]


@family([dict(K=k, M=m) for k in range(4) for m in (0, 1)])
def tuples(K, M):
    ty, val, names, total = TUPLES[K]
    s = " + ".join(f".({n} as int)" for n in names)
    direct = "if v % 3 == 0 { panic!(\"three\"); }" if M else "let _c := check(v);"
    return CHECK + f'''using group = {ty};
group give = fn(int v) {{ {direct} return {val}; }}
group safe = fn(int v) nopanic! {{ let g := give(v); return g; }}
void work = fn(int* sum) {{ let i := 0; while i < 300 {{ if let {", ".join(names)} := safe(i); true {{ let _a := atomic! add(sum, {s}); }} i++; }} }}
''' + main('    let s := room(16) as int*; together(::work, s, 3); io.printf("%\\n", s.*);'), f"{3*sum(total(i) for i in range(300) if i % 3)}\n"


@family([dict(K=k) for k in range(12)])
def panic_places(K):
    # where the call that panics is
    f = lambda v: v if v % 3 else None
    body, calc = [
        ("if check(v) > 0 { return 5; } 6", lambda v: 5),
        ("let i := 0; while check(v + i * 3) < 0 { i++; } i + 8", lambda v: 8),
        ("let s := 0; for let i : 0..4 { s += check(v + i * 3); } s", lambda v: 4 * v + 18),
        ("let b := v > 500 && check(v) > 0; if b { 1 } else { 2 }", None),
        ("let b := v > 500 || check(v) > 0; if b { 1 } else { 2 }", None),
        ("switch check(v) { case 1 : { return 10; } case 2 : { return 20; } default : { return 30; } } 0", lambda v: {1: 10, 2: 20}.get(v, 30)),
        ("let t := .[int; 3] { check(v), 2, check(v) }; t[0] + t[1] + t[2]", lambda v: 2 * v + 2),
        ("let x := 4; let p := &x; p.* = check(v); x", lambda v: v),
        ("let x := if v > 2 { check(v) } else { 1 }; x", None),
        ("return check(v) * check(v);", lambda v: v * v),
        ("let x := { int -> check(v) + 1 }; x", lambda v: v + 1),
        ("let x := 0; { x = check(v); } x - 1", lambda v: v - 1),
    ][K]
    special = {3: lambda v: (1 if v % 3 else 0) if v > 500 else 2, 4: lambda v: 1 if v > 500 or v % 3 else 0, 8: lambda v: (v if v % 3 else 0) if v > 2 else 1}
    want = special[K] if calc is None else (lambda v: calc(v) if v % 3 else 0)
    return CHECK + f'''int calc = fn(int v) {{ {body} }}
int safe = fn(int v) nopanic! {{ calc(v) }}
void work = fn(int* sum) {{ let i := 0; while i < 600 {{ let _a := atomic! add(sum, safe(i)); i++; }} }}
''' + main('    let s := room(16) as int*; together(::work, s, 4); io.printf("%\\n", s.*);'), f"{4*sum(want(v) for v in range(600))}\n"


@family([dict(K=k) for k in range(6)])
def nopanic_shapes(K):
    code, want = [
        # one inside of the other: the first one stops it, and the second goes on
        ("int in = fn(int v) nopanic! { check(v) }\nint safe = fn(int v) nopanic! { in(v) + 100 }\n", lambda v: (v if v % 3 else 0) + 100),
        # mutual recursion
        ("bool even = fn(int v) { if v == 0 { return true; } odd(v - 1) }\nbool odd = fn(int v) { if v == 0 { panic!(\"odd\"); } even(v - 1) }\nint safe = fn(int v) nopanic! { if even(v % 40) { 3 } else { 4 } }\n", lambda v: 3 if v % 40 % 2 == 0 else 0),
        # with a concept
        ("concept Adds = T where (T) T.add_to(T);\nextend Adds for int { int add_to = fn(self, int o) { self.* + o } }\nextend Adds for uint8 { uint8 add_to = fn(self, uint8 o) { self.* + o } }\nT pick = fn<T: Adds>(T a, b, int v) { if v % 3 == 0 { panic!(\"g\"); } a.add_to(b) }\nT both = fn<T: Adds>(T a, b, int v) nopanic! { pick(a, b, v) }\nint safe = fn(int v) { both(v, 1, v) + .(both(2 as uint8, 3 as uint8, v) as int) }\n", lambda v: v + 6 if v % 3 else 0),
        # methods
        ("using num = |int|;\nextend num { int get = fn(self) { check(self->0.*) } int safe = fn(self) nopanic! { self.*.get() * 2 } }\nnum make = fn(int v) { return v,; }\nint safe = fn(int v) { let n := make(v); n.safe() }\n", lambda v: v * 2 if v % 3 else 0),
        # with a namespace, and as `->`
        ("namespace a.b { int f = fn(int v) { check(v) } }\nint safe = fn(int v) nopanic! -> a.b.f(v) + 1;\n", lambda v: v + 1 if v % 3 else 0),
        # both
        ("int safe = fn(int v) volatile! nopanic! { let x := v; let p := &x; p.* += 1; let c := check(v); c + p.* }\n", lambda v: 2 * v + 1 if v % 3 else 0),
    ][K]
    if K == 4: code = code.replace("namespace a.b { ", "namespace a { namespace b { ").replace("check(v) } }", "check(v) } } }", 1)
    return CHECK + code + '''void work = fn(int* sum) { let i := 0; while i < 600 { let _a := atomic! add(sum, safe(i)); i++; } }
''' + main('    let s := room(16) as int*; together(::work, s, 4); io.printf("%\\n", s.*);'), f"{4*sum(want(v) for v in range(600))}\n"


@family([dict(HOW=h, C=c) for h in ("workers", "parallel", "channel", "start") for c in (50, 333)])
def goes_on(HOW, C):
    # a job that fails doesn't stop the ones after it
    good = [v for v in range(C) if v % 3]
    head = CHECK + '''CHANNEL(pipe, int)
using state = |int, int, int, pipe|;
void one = fn(state* s, int v) nopanic! { defer count(s); let c := check(v); let _a := atomic! add(s->0, c); }
void count = fn(state* s) { let _c := atomic! add(s->1, 1); }
void job = fn(state* s) { one(s, atomic! add(s->2, 1)); }
void part = fn(state* s, int from, int to) { let i := from; while i < to { one(s, i); i++; } }
void takes = fn(state* s) { let c := s->3; let going := true; while going { if let v, ok := c.*.receive(); ok { one(s, v); } else { going = false; } } }
void direct = fn(state* s) nopanic! { defer count(s); let c := check(atomic! add(s->2, 1)); let _a := atomic! add(s->0, c); }
'''
    how = {"workers": "let w := workers.init(4); let i := 0; while i < @C@ { w.run(::job, s); i++; } w.wait(); w.deinit();", "parallel": "parallel(@C@, ::part, s);",
           "channel": "s->3.* = pipe.init(4); let a := thread.start(::takes, s); let b := thread.start(::takes, s); let c := s->3; let i := 0; while i < @C@ { let _r := c.*.send(i); i++; } c.*.close(); a.join(); b.join();",
           "start": "let i := 0; while i < @C@ { let t := thread.start(::direct, s); t.join(); i++; }"}[HOW]
    return head + main("    let s := room(512) as state*; " + how + ' io.printf("% %\\n", s->0.*, s->1.*);'), f"{sum(good)} {C}\n"


@family([dict(K=k) for k in range(4)])
def defer_order(K):
    want = ["3 2 1 0 ", "3 2 1 0 ", "2 1 0 ", "9 1 0 "][K]
    body = ['defer say(1); defer say(2); defer say(3); panic!("x");', 'defer say(1); if v > 0 { defer say(2); defer say(3); panic!("x"); }',
            'defer say(1); defer say(2); let _c := check(3); defer say(3);', 'defer say(1); defer fails(); panic!("x");'][K]
    return CHECK + '''void say = fn(int n) { io.printf("% ", n); }
void fails = fn() { say(9); panic!("again"); }
void f = fn(int v) { @B@ }
void work = fn(int* v) nopanic! { defer say(0); f(v.*); say(77); }
'''.replace("@B@", body) + main('    let v := room(16) as int*; v.* = 1; together(::work, v, 1); together(::work, v, 1); io.println("end");'), want * 2 + "end\n"


# ---------------------------------------------------------------------------------- panic!

def where(code, text):
    n = (PRELUDE + code).split(text)[0]; line = n.count("\n") + 1
    return f"src/main.crl:{line}:{len(n) - (n.rfind(chr(10)) + 1) + 1}"


@family([dict(K=k) for k in range(8)])
def ends_the_program(K):
    # in a thread, with others that never end
    others = K % 3; hook = K >= 4; deep_ = K % 2
    code = '''void forever = fn(int* p) { while true { let _a := atomic! add(p, 1); thread_yield(); } }
int down = fn(int n) { if n == 0 { panic!("no more"); } down(n - 1) + 1 }
void work = fn(int* p) { let _d := down(''' + ("30" if deep_ else "0") + '''); io.println("never"); }
''' + ('void on_panic = fn(c_strz why, c_strz place) { io.printf("hook % %\\n", why, place); }\n' if hook else "")
    code += main('    let p := room(16) as int*; io.println("start");' + " let t@ := thread.start(::forever, p);".replace("@", "a") * (others > 0) + " let tb := thread.start(::forever, p);" * (others > 1) + ' let t := thread.start(::work, p); t.join(); io.println("never");')
    at = where(code, 'panic!("no more")')
    return code, "start\n" + (f"hook no more {at}\n" if hook else "") + f"panic at {at}: no more\n", 101


@family([dict(N=n) for n in (1, 3, 10)])
def nopanic_then_panic(N):
    code = CHECK + '''int safe = fn(int v) nopanic! { check(v) }
void work = fn(int* n) { let i := 0; while i < @N@ { let _s := safe(3); let _a := atomic! add(n, 1); i++; } }
void last = fn(int* n) { io.printf("%\\n", atomic! load(n)); let _c := check(6); }
'''.replace("@N@", str(N)) + main('    let n := room(16) as int*; together(::work, n, 4); together(::last, n, 1);')
    return code, f"{4*N}\npanic at {where(code, 'panic!')}: three\n", 101


# ---------------------------------------------------------------------------------- the orders

@family([dict(O=o, K=k) for o in ("monotonic", "acquire", "release", "acq_rel", "seq_cst") for k in range(3)])
def orders(O, K):
    # no operation is lost in any order, and what comes back is the same
    t, n = [("uint8", 3), ("int32", 4), ("int64", 6)][K]
    fails = "acquire" if O in ("acquire", "acq_rel") else "seq_cst" if O == "seq_cst" else "monotonic"
    return '''using state = |@T@, @T@, @T@, int|;
void work = fn(state* s) {
    let i := 0;
    while i < 3000 {
        let _a := atomic! add(s->0, 5, .@O@); let _b := atomic! sub(s->0, 2, .@O@); let _c := atomic! xor(s->1, 9, .@O@);
        let was := atomic! load(s->2, .@F@); let going := true;
        while going { let now := atomic! cas(s->2, was, was + 1, .@O@); if now == was { going = false; } else { was = now; } }
        i++;
    }
}
'''.replace("@T@", t).replace("@F@", fails) + main(f'''    let s := room(64) as state*; together(::work, s, {n}); let x := 12 as {t}; let p := &x;
    let a := atomic! or(p, 3, .@O@); let b := atomic! and(p, 6, .@O@); let c := atomic! swap(p, 50, .@O@); let d := atomic! cas(p, 50, 51, .@O@); let e := atomic! cas(p, 50, 52, .@O@);
    io.printf("% % % % % % % % %\\n", s->0.*, s->1.*, s->2.*, a, b, c, d, e, x);'''), f"{wrap(9000*n, t)} 0 {wrap(3000*n, t)} 12 15 6 50 51 51\n"


@family([dict(K=k) for k in range(8)])
def released(K):
    # what is written before the `release` is seen after the `acquire`
    put = ["d.* = i; atomic! store(f, i, .release);", "d.* = i; let _s := atomic! swap(f, i, .release);", "d.* = i; let _s := atomic! add(f, 1, .acq_rel);",
           "d.* = i; atomic! fence(.release); atomic! store(f, i, .monotonic);", "d.* = i; let _s := atomic! cas(f, i - 1, i, .release);", "atomic! store(d, i, .monotonic); atomic! store(f, i, .release);",
           "d.* = i; atomic! fence(.acq_rel); let _s := atomic! add(f, 1, .monotonic);", "d.* = i; atomic! store(f, i);"][K]
    see = ["atomic! load(f, .acquire)", "atomic! add(f, 0, .acquire)", "atomic! load(f, .acquire)", "looks(f)", "atomic! cas(f, -5, -5, .acquire)", "atomic! or(f, 0, .acq_rel)", "looks(f)", "atomic! load(f, .acquire)"][K]
    return '''using state = |int, int, int, int|;
int looks = fn(int* f) { let v := atomic! load(f, .monotonic); atomic! fence(.acquire); v }
void writes = fn(state* s) { let d := s->0; let f := s->1; let i := 1; while i <= 4000 { ''' + put + ''' while atomic! load(s->2, .acquire) != i { thread_yield(); } i++; } }
void reads = fn(state* s) {
    let d := s->0; let f := s->1; let i := 1;
    while i <= 4000 { while ''' + see + ''' != i { thread_yield(); } if d.* != i { s->3.* += 1; } atomic! store(s->2, i, .release); i++; }
}
''' + main('    let s := room(64) as state*; let a := thread.start(::writes, s); let b := thread.start(::reads, s); a.join(); b.join(); io.printf("% bad %\\n", s->2.*, s->3.*);'), "4000 bad 0\n"


@family([dict(K=k, N=n) for k in range(3) for n in (2, 5)])
def orders_lock(K, N):
    take, give = [("while atomic! swap(l, 1, .acquire) != 0 { thread_yield(); }", "atomic! store(l, 0, .release);"),
                  ("while atomic! cas(l, 0, 1, .acquire) != 0 { while atomic! load(l, .monotonic) != 0 { thread_yield(); } }", "let _u := atomic! swap(l, 0, .release);"),
                  ("let me := atomic! add(l, 1, .monotonic); while atomic! load(s->3, .acquire) != me { thread_yield(); }", "atomic! store(s->3, me + 1, .release);")][K]
    return '''using state = |int, int, int, int|;
void work = fn(state* s) { let l := s->0; let i := 0; while i < 1000 { ''' + take + ''' s->1.* += 1; if s->1.* % 2 == 0 { s->2.* += 3; } else { s->2.* -= 1; } ''' + give + ''' i++; } }
''' + main('    let s := room(64) as state*; together(::work, s, @N@); io.printf("% %\\n", s->1.*, s->2.*);'), f"{N*1000} {N*1000}\n"


@family([dict(N=n) for n in (2, 4, 8)])
def orders_references(N):
    # who takes the last one sees all that the others wrote
    return '''using state = |int, int*, int|;
void work = fn(state* s) {
    let me := atomic! add(s->2, 1, .monotonic); let v := s->1.*; v[me] = me + 1;
    if atomic! sub(s->0, 1, .release) == 1 { atomic! fence(.acquire); let i := 0; let sum := 0; while i < @N@ { sum += v[i]; i++; } io.printf("%\\n", sum); }
}
''' + main('    let s := room(64) as state*; s->0.* = @N@; s->1.* = room(200) as int*; together(::work, s, @N@);'), f"{N*(N+1)//2}\n"


# ---------------------------------------------------------------------------------- made at random

@family([dict(SEED=k) for k in range(24)])
def random_calls(SEED):
    # functions that call each other, with `defer`, blocks, loops, panics and some `nopanic!`. Each step is
    # written in a number of the thread, so the order counts too
    r = random.Random(SEED); n = 7; marks = itertools.count(1)
    safe = [i == 0 or r.random() < .25 for i in range(n)]; vol = [r.random() < .2 for _ in range(n)]

    def block(i, depth):
        out = []
        for _ in range(r.randint(2, 4)):
            k = r.choice(["mark", "defer", "panic", "call", "call", "sum"] + ["if", "loop", "force"] * (depth < 2))
            if k in ("mark", "defer"): out.append((k, next(marks)))
            elif k == "panic": m = r.randint(2, 9); out.append((k, m, r.randrange(m)))
            elif k in ("call", "sum") and i + 1 < n: out.append((k, r.randrange(i + 1, n), r.randint(0, 9)))
            elif k == "if": m = r.randint(2, 3); out.append((k, m, r.randrange(m), block(i, depth + 1), block(i, depth + 1)))
            elif k == "loop": out.append((k, r.randint(1, 3), block(i, depth + 1)))
            elif k == "force": out.append((k, block(i, depth + 1)))
        return out or [("mark", next(marks))]
    bodies = [block(i, 0) for i in range(n)]
    names = itertools.count()

    def text(b, pad="    "):
        out = ""
        for s in b:
            if s[0] == "mark": out += f"{pad}mark(p, {s[1]});\n"
            elif s[0] == "defer": out += f"{pad}defer mark(p, {s[1]});\n"
            elif s[0] == "panic": out += f'{pad}if v % {s[1]} == {s[2]} {{ panic!("at random"); }}\n'
            elif s[0] == "call": out += f"{pad}total += f{s[1]}(p, v + {s[2]});\n"
            elif s[0] == "sum": out += f"{pad}if f{s[1]}(p, v + {s[2]}) % 2 == 0 && f{s[1]}(p, v) > 3 {{ total += 1; }}\n"
            elif s[0] == "if": out += f"{pad}if v % {s[1]} == {s[2]} {{\n{text(s[3], pad + '    ')}{pad}}} else {{\n{text(s[4], pad + '    ')}{pad}}}\n"
            elif s[0] == "loop": x = f"i{next(names)}"; out += f"{pad}for let {x} : 0..{s[1]} {{\n{text(s[2], pad + '    ')}{pad}}}\n"
            else: out += f"{pad}volatile! {{\n{text(s[1], pad + '    ')}{pad}}}\n"
        return out
    code = "void mark = fn(uint32* p, int k) { p.* = p.* * 31 + .(k as uint32); }\n"
    for i in reversed(range(n)):
        how = " volatile!" * vol[i] + " nopanic!" * safe[i]
        code += f"int f{i} = fn(uint32* p, int v){how} {{\n    let total := v % 5;\n{text(bodies[i])}    total\n}}\n"

    class Panic(Exception): pass
    acc = 0
    def mark(k):
        nonlocal acc; acc = (acc * 31 + k) % 2**32
    def play(b, v, total):
        later = []
        try:
            for s in b:
                if s[0] == "mark": mark(s[1])
                elif s[0] == "defer": later.append(s[1])
                elif s[0] == "panic":
                    if v % s[1] == s[2]: raise Panic
                elif s[0] == "call": total += call(s[1], v + s[2])
                elif s[0] == "sum": total += call(s[1], v + s[2]) % 2 == 0 and call(s[1], v) > 3
                elif s[0] == "if": total = play(s[3 if v % s[1] == s[2] else 4], v, total)
                elif s[0] == "loop":
                    for _ in range(s[1]): total = play(s[2], v, total)
                else: total = play(s[1], v, total)
        finally:
            for k in reversed(later): mark(k)
        return total
    budget = 0
    def call(i, v):
        nonlocal budget; budget += 1
        if budget > 60000: raise OverflowError
        try: return play(bodies[i], v, v % 5)
        except Panic:
            if safe[i]: return 0
            raise
    try: total = sum(call(0, v) for v in range(40))
    except OverflowError: return random_calls_again(SEED)
    return code + '''using state = |int, int, uint32|;
void work = fn(state* s) {
    let mine := 0 as uint32; let v := 0; let total := 0;
    while v < 40 { total += f0(&mine, v); v++; }
    let _a := atomic! add(s->0, total); let _b := atomic! add(s->1, 1); let _c := atomic! add(s->2, mine);
}
''' + main('    let s := room(32) as state*; together(::work, s, 4); io.printf("% % %\\n", s->0.*, s->1.*, s->2.*);'), f"{4*total} 4 {4*acc % 2**32}\n"


def random_calls_again(seed): return random_calls(seed + 1000)      # that one was too long


@family([dict(SEED=k) for k in range(14)])
def random_atomics(SEED):
    # each cell only has operations whose order doesn't matter: what is left doesn't depend on who goes first
    r = random.Random(SEED); cells = [(r.choice(INTS), r.choice(["sum", "or", "and", "xor"]), r.getrandbits(62)) for _ in range(5)]
    cells = [(t, k, wrap(v, t)) for t, k, v in cells]; ops = []; threads = r.choice([2, 3, 4, 6])
    for _ in range(14):
        c = r.randrange(5); t, k, _v = cells[c]; op = {"sum": r.choice(["add", "sub"])}.get(k, k)
        ops.append((c, op, r.randrange(1, 120), r.random() < .5, r.random() < .3))
    lit = lambda v, t: f"0 - {-v} as {t}" if False else str(v)
    code = "using state = |" + ", ".join(t for t, *_ in cells) + ", int|;\nvoid work = fn(state* s) {\n    let seen := 0; let i := 0;\n    while i < 400 {\n"
    for j, (c, op, v, used, by_i) in enumerate(ops):
        arg = f".(({v} + i) % 100) as {cells[c][0]}".replace("((", "(.(") if by_i else str(v)
        code += f"        let a{j} := atomic! {op}(s->{c}, {arg});" + (f" if a{j} == {cells[c][0] and 1} {{ seen++; }}" if used else "") + "\n"
    code += "        i++;\n    }\n    if seen >= 0 { let _d := atomic! add(s->5, 1); }\n}\n"
    end = [v & ((1 << 64) - 1) for *_x, v in cells]
    for i in range(400):
        for c, op, v, _u, by_i in ops:
            v = (v + i) % 100 if by_i else v
            for _ in range(threads):
                end[c] = {"add": end[c] + v, "sub": end[c] - v, "or": end[c] | v, "and": end[c] & v, "xor": end[c] ^ v}[op]
    start = "".join(f" s->{i}.* = .({v & (2**63-1) if v >= 0 else v}) as {t};" for i, (t, _k, v) in enumerate(cells))
    return code + main(f'    let s := room(128) as state*;{start} together(::work, s, {threads}); io.printf("% % % % % %\\n", ' + ", ".join(f"s->{i}.*" for i in range(6)) + ");"), " ".join(str(wrap(e, t)) for e, (t, *_x) in zip(end, cells)) + f" {threads}\n"


@family([dict(SEED=k) for k in range(16)])
def random_volatile(SEED):
    # reads, writes, variables with their address taken and loops, with parts in `volatile!` and parts not
    r = random.Random(SEED); t = r.choice(["int8", "uint8", "int16", "uint16", "int32", "uint32", "int64"]); lines = []; mem = [0] * 8; x = [1, 2, 3]
    acts = []
    for _ in range(26):
        k = r.choice(["w", "r", "rmw", "x", "ptr", "copy", "same", "loop"])
        acts.append((k, r.randrange(8), r.randrange(8), r.randrange(3), r.randrange(3), r.randint(1, 60), r.random() < .5))
    for k, a, b, c, d, n, forced in acts:
        s = {"w": f"p[{a}] = {n};", "r": f"x{c} = p[{a}];", "rmw": f"p[{a}] += p[{b}];", "x": f"x{c} = x{d} * {n};", "ptr": f"q{c}.* += {n}; p[{a}] = x{c};",
             "copy": f"p[{a}] = q{d}.*; p[{b}] = p[{a}];", "same": f"p[{a}] = {n}; p[{a}] = p[{a}] + p[{a}]; x{c} = p[{a}];",
             "loop": f"for let i{len(lines)} : 0..3 {{ p[{a}] += x{c}; q{c}.* += p[{b}]; }}"}[k]
        lines.append(f"        volatile! {{ {s} }}" if forced else "        " + s)
    turns = 20
    for _ in range(turns):
        for k, a, b, c, d, n, _f in acts:
            w = lambda v: wrap(v, t)
            if k == "w": mem[a] = w(n)
            elif k == "r": x[c] = mem[a]
            elif k == "rmw": mem[a] = w(mem[a] + mem[b])
            elif k == "x": x[c] = w(x[d] * n)
            elif k == "ptr": x[c] = w(x[c] + n); mem[a] = x[c]
            elif k == "copy": mem[a] = x[d]; mem[b] = mem[a]
            elif k == "same": mem[a] = w(n); mem[a] = w(mem[a] * 2); x[c] = mem[a]
            else:
                for _i in range(3): mem[a] = w(mem[a] + x[c]); x[c] = w(x[c] + mem[b])
    total = sum(v * (i + 1) for i, v in enumerate(mem)) + sum(x)
    return f"using cell = {t};\nvoid work = fn(int* sum) {{\n    let p := room(64) as cell*; let x0 := 1 as cell; let x1 := 2 as cell; let x2 := 3 as cell; let q0 := &x0; let q1 := &x1; let q2 := &x2; let turn := 0;\n    while turn < {turns} {{\n" + "\n".join(lines) + "\n        turn++;\n    }\n    let i := 0; let mine := .(x0 as int) + .(x1 as int) + .(x2 as int);\n    while i < 8 { mine += .(p[i] as int) * .(i + 1); i++; }\n    let _a := atomic! add(sum, mine);\n}\n" + main('    let s := room(16) as int*; together(::work, s, 4); io.printf("%\\n", s.*);'), f"{wrap(4*total, 'int64')}\n"


def all_programs():
    out = {}
    for name, cases, fn in FAMILIES:
        for i, case in enumerate(cases):
            code, want, *end = fn(**case)
            for k, v in case.items(): code = code.replace(f"@{k}@", str(v))
            out[f"{name}_{i}"] = (PRELUDE + code, want, end[0] if end else 0)
    for name, (code, want) in order_programs().items(): out[name] = (PRELUDE + code, want, 0)
    return out


if __name__ == "__main__":
    all_ = all_programs(); print(len(all_), "programs,", len({c for c, *_ in all_.values()}), "different,", len(FAMILIES), "families")
