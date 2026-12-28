const std = @import("std");
const linux = std.os.linux;

const lanes = 16;

// 16 searches at a time: while one waits for the memory, the others go on
fn places(a: []const u64, x: *const [lanes]u64, many: usize) u64 {
    var low: [lanes]usize = @splat(0);
    var left = a.len;
    while (left > 1) {
        const half = left / 2;
        for (&low, x) |*at, y| at.* += if (a[at.* + half - 1] < y) half else 0;
        left -= half;
    }
    var total: u64 = 0;
    for (low[0..many], x[0..many]) |at, y| total += at + @intFromBool(a[at] < y);
    return total;
}

fn solve(n: u64) u64 {
    const a = array(u64, 1048576);
    for (a, 0..) |*x, i| x.* = i * 2048;
    var seed: u64 = 42;
    var total: u64 = 0;
    var i: u64 = 0;
    while (i < n) : (i += lanes) {
        var x: [lanes]u64 = @splat(0);
        const many = @min(lanes, n - i);
        for (x[0..many]) |*y| y.* = next(&seed);
        total += places(a, &x, many);
    }
    return total;
}

fn next(seed: *u64) u64 {
    seed.* = (seed.* * 1103515245 + 12345) % 2147483648;
    return seed.*;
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
