const std = @import("std");
const linux = std.os.linux;

fn solve(n: u64) u64 {
    var seed: u64 = 42;
    const a = array(u8, n);
    const b = array(u8, n);
    for (a, b) |*x, *y| {
        x.* = @truncate(next(&seed) >> 16 & 3);
        y.* = @truncate(next(&seed) >> 16 & 3);
    }
    const row = array(u64, n);
    for (a) |x| {
        var diagonal: u64 = 0;
        var left: u64 = 0;
        for (row, b) |*cell, y| {
            const above = cell.*;
            left = if (x == y) diagonal + 1 else @max(above, left);
            cell.* = left;
            diagonal = above;
        }
    }
    return row[n - 1];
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
