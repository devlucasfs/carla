const std = @import("std");
const linux = std.os.linux;

fn quicksort(a: []u64) void {
    if (a.len < 24) {
        for (1..@max(a.len, 1)) |i| {
            const x = a[i];
            var j = i;
            while (j > 0 and a[j - 1] > x) : (j -= 1) a[j] = a[j - 1];
            a[j] = x;
        }
        return;
    }
    std.mem.swap(u64, &a[0], &a[(a.len - 1) / 2]);
    const pivot = a[0];
    const rest = a[1..];
    var small: usize = 0;
    for (rest) |*to| {
        const x = to.*;
        to.* = rest[small];
        rest[small] = x;
        small += @intFromBool(x < pivot);
    }
    std.mem.swap(u64, &a[0], &a[small]);
    quicksort(a[0..small]);
    quicksort(a[small + 1 ..]);
}

fn solve(n: u64) u64 {
    var seed: u64 = 42;
    const a = array(u64, n + 2);
    for (a) |*x| x.* = next(&seed);
    a[0] = 0;
    quicksort(a[1 .. n + 1]);
    return digest(a[0 .. n + 1]);
}

fn next(seed: *u64) u64 {
    seed.* = (seed.* * 1103515245 + 12345) % 2147483648;
    return seed.*;
}

fn digest(a: []const u64) u64 {
    var h: u64 = 0;
    for (a) |x| h = (h * 31 + x) % 1000000007;
    return h;
}

fn array(comptime T: type, n: usize) []T {
    const a = std.heap.page_allocator.alloc(T, n) catch unreachable;
    @memset(a, 0);
    return a;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
