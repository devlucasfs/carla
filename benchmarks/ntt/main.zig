const std = @import("std");
const linux = std.os.linux;

fn next(seed: u64) u64 {
    return (seed * 1103515245 + 12345) % 2147483648;
}

fn array(comptime T: type, n: usize) []T {
    const a = std.heap.page_allocator.alloc(T, n) catch unreachable;
    @memset(a, 0);
    return a;
}

const PRIME: u64 = 998244353;

fn power(base: u64, exponent: u64) u64 {
    var result: u64 = 1;
    var b = base;
    var e = exponent;
    while (e > 0) : (e >>= 1) {
        if (e & 1 == 1) result = result * b % PRIME;
        b = b * b % PRIME;
    }
    return result;
}

fn transform(a: []u64, roots: []u64, root: u64) void {
    var j: u64 = 0;
    for (1..a.len) |i| {
        var bit = a.len >> 1;
        while (j & bit != 0) : (bit >>= 1) j ^= bit;
        j ^= bit;
        if (i < j) std.mem.swap(u64, &a[i], &a[j]);
    }
    var width: u64 = 1;
    while (width < a.len) : (width *= 2) {
        const step = power(root, a.len / (width * 2));
        roots[0] = 1;
        for (1..width) |i| roots[i] = roots[i - 1] * step % PRIME;
        var start: u64 = 0;
        while (start < a.len) : (start += width * 2) {
            const low = a[start..][0..width];
            const high = a[start + width ..][0..width];
            for (low, high, roots[0..width]) |*l, *h, r| {
                const x = l.*;
                const y = h.* * r % PRIME;
                l.* = if (x + y >= PRIME) x + y - PRIME else x + y;
                h.* = if (x >= y) x - y else x + PRIME - y;
            }
        }
    }
}

fn solve(n: u64) u64 {
    const size = @as(u64, 1) << @intCast(n);
    const a = array(u64, size);
    const roots = array(u64, size);
    var seed: u64 = 42;
    for (a[0 .. size / 2]) |*x| {
        seed = next(seed);
        x.* = seed % PRIME;
    }
    const root = power(3, (PRIME - 1) / size);
    transform(a, roots, root);
    for (a) |*x| x.* = x.* * x.* % PRIME;
    transform(a, roots, power(root, PRIME - 2));
    var h: u64 = 0;
    for (a) |x| h = (h * 31 + x) % 1000000007;
    return h;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
