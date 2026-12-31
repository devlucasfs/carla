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

fn encode(from: []const u8, to: []u8, letters: *const [64]u8) void {
    var i: usize = 0;
    var k: usize = 0;
    while (i + 3 <= from.len) {
        const bits = @as(u64, from[i]) << 16 | @as(u64, from[i + 1]) << 8 | from[i + 2];
        to[k] = letters[bits >> 18];
        to[k + 1] = letters[bits >> 12 & 63];
        to[k + 2] = letters[bits >> 6 & 63];
        to[k + 3] = letters[bits & 63];
        i += 3;
        k += 4;
    }
}

fn solve(n: u64) u64 {
    const letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const from = array(u8, 786432);
    const to = array(u8, from.len / 3 * 4);
    var seed: u64 = 42;
    for (from) |*x| {
        seed = next(seed);
        x.* = @truncate(seed >> 16);
    }
    var h: u64 = 0;
    for (0..n) |turn| {
        from[turn] = @truncate(turn);
        encode(from, to, letters);
        h = (h * 31 + to[turn * 7]) % 1000000007;
    }
    for (to) |x| h = (h * 31 + x) % 1000000007;
    return h;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
