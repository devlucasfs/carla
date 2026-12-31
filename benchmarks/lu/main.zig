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

fn solve(n: u64) i64 {
    const a = array(f64, n * n);
    var seed: u64 = 42;
    for (a) |*x| {
        seed = next(seed);
        x.* = @as(f64, @floatFromInt((seed >> 16) % 1000)) / 1000;
    }
    for (0..n) |i| a[i * n + i] += @floatFromInt(n);
    for (0..n) |k| {
        const top = a[k * n + k .. (k + 1) * n];
        for (k + 1..n) |i| {
            const row = a[i * n + k ..][0..top.len];
            const times = row[0] / top[0];
            row[0] = times;
            for (row[1..], top[1..]) |*x, t| x.* -= times * t;
        }
    }
    var total: f64 = 0;
    for (0..n) |i| total += a[i * n + i];
    return @intFromFloat(total * 1e6);
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
