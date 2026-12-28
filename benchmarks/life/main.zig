const std = @import("std");
const linux = std.os.linux;

const lanes = 16;

// 16 places at a time
fn part(up: *const [lanes + 2]u8, mid: *const [lanes + 2]u8, down: *const [lanes + 2]u8, out: *[lanes]u8) void {
    var made: [lanes]u8 = undefined;
    for (&made, 1..) |*to, x| {
        const around = up[x - 1] +% up[x] +% up[x + 1] +% mid[x - 1] +% mid[x + 1] +% down[x - 1] +% down[x] +% down[x + 1];
        to.* = @intFromBool((around | mid[x]) == 3);
    }
    out.* = made;
}

fn step(now: []const u8, after: []u8, side: usize) void {
    for (1..side - 1) |y| {
        const row = y * side;
        var x: usize = 0;
        while (true) {
            part(now[row - side + x ..][0 .. lanes + 2], now[row + x ..][0 .. lanes + 2], now[row + side + x ..][0 .. lanes + 2], after[row + x + 1 ..][0..lanes]);
            if (x == side - 2 - lanes) break;
            x = @min(x + lanes, side - 2 - lanes); // the last part has some of the ones before
        }
    }
}

fn solve(n: u64) u64 {
    const side = 512;
    const a = array(u8, side * side);
    const b = array(u8, side * side);
    var seed: u64 = 42;
    for (a) |*x| x.* = @truncate(next(&seed) >> 16 & 1);
    for (0..n) |_| {
        step(a, b, side);
        step(b, a, side);
    }
    var alive: u64 = 0;
    for (a) |x| alive += x;
    return alive;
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
