const std = @import("std");
const linux = std.os.linux;

fn array(comptime T: type, n: usize) []T {
    const a = std.heap.page_allocator.alloc(T, n) catch unreachable;
    @memset(a, 0);
    return a;
}

fn solve(n: u64) i64 {
    var a = array(f64, n * n);
    var b = array(f64, n * n);
    @memset(a[0..n], 100);
    @memset(b[0..n], 100);
    for (0..100) |_| {
        for (1..n - 1) |y| {
            const above = a[(y - 1) * n ..][0..n];
            const row = a[y * n ..][0..n];
            const below = a[(y + 1) * n ..][0..n];
            const to = b[y * n ..][0..n];
            for (to[1 .. n - 1], above[1 .. n - 1], below[1 .. n - 1], row[0 .. n - 2], row[2..n]) |*t, up, down, left, right| {
                t.* = 0.25 * (up + down + left + right);
            }
        }
        std.mem.swap([]f64, &a, &b);
    }
    var total: f64 = 0;
    for (a) |x| total += x;
    return @intFromFloat(total * 1e6);
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
