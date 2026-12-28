const std = @import("std");
const linux = std.os.linux;

const length = 12;

fn countMatches(text: []const u8, pattern: *const [length]u8) u64 {
    var count: u64 = 0;
    for (0..text.len - length + 1) |i| {
        const here = text[i..][0..length];
        if (std.mem.eql(u8, here[0..8], pattern[0..8]) and std.mem.eql(u8, here[8..], pattern[8..])) count += 1;
    }
    return count;
}

fn solve(n: u64) u64 {
    var seed: u64 = 42;
    const text = array(u8, 1048576);
    for (text) |*x| x.* = @truncate((next(&seed) >> 16 & 1) + 97);
    var total: u64 = 0;
    for (0..n) |round| total += countMatches(text, text[round * 1000 ..][0..length]);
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
