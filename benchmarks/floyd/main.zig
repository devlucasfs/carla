const std = @import("std");
const linux = std.os.linux;

fn solve(n: u64) u64 {
    var seed: u64 = 42;
    const dist = array(u64, n * n);
    for (dist) |*d| d.* = (next(&seed) >> 16) % 10000 + 1;
    const through = array(u64, n);
    for (0..n) |k| {
        @memcpy(through, dist[k * n ..][0..n]);
        for (0..n) |i| {
            const row = dist[i * n ..][0..n];
            const first = row[k];
            var j: usize = 0;
            while (j + 8 <= n) : (j += 8) {
                for (row[j..][0..8], through[j..][0..8]) |*to, second| to.* = @min(to.*, first + second);
            }
            while (j < n) : (j += 1) row[j] = @min(row[j], first + through[j]);
        }
    }
    var total: u64 = 0;
    for (dist) |d| total += d;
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
