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

fn solve(n: u64) u64 {
    var a = array(u64, n);
    var b = array(u64, n);
    var seed: u64 = 42;
    for (a) |*x| {
        seed = next(seed);
        x.* = seed;
    }
    for ([_]u6{ 0, 8, 16, 24 }) |shift| {
        var places: [256]u64 = @splat(0);
        for (a) |x| places[x >> shift & 255] += 1;
        var sum: u64 = 0;
        for (&places) |*place| {
            const many = place.*;
            place.* = sum;
            sum += many;
        }
        for (a) |x| {
            const place = &places[x >> shift & 255];
            b[place.*] = x;
            place.* += 1;
        }
        std.mem.swap([]u64, &a, &b);
    }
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
