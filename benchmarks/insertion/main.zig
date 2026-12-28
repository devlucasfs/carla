const std = @import("std");
const linux = std.os.linux;

// While eight numbers are bigger, all of them move at once
fn insertionSort(a: []u64) void {
    for (1..a.len) |i| {
        const x = a[i];
        var j = i;
        while (j >= 8 and a[j - 8] > x) : (j -= 8) {
            const part: [8]u64 = a[j - 8 ..][0..8].*;
            a[j - 7 ..][0..8].* = part;
        }
        while (j > 0 and a[j - 1] > x) : (j -= 1) a[j] = a[j - 1];
        a[j] = x;
    }
}

fn solve(n: u64) u64 {
    var seed: u64 = 42;
    const a = array(u64, n);
    for (a) |*x| x.* = next(&seed);
    insertionSort(a);
    return digest(a);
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
