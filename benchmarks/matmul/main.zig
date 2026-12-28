const std = @import("std");
const linux = std.os.linux;

fn solve(n: u64) u64 {
    const a = array(u64, n * n);
    const b = array(u64, n * n);
    for (a, b, 0..) |*x, *y, i| {
        x.* = i % 7 + 1;
        y.* = i % 5 + 1;
    }
    const sums = array(u64, n);
    var total: u64 = 0;
    for (0..n) |row| {
        @memset(sums, 0);
        for (a[row * n ..][0..n], 0..) |x, k| {
            const other = b[k * n ..][0..n];
            var col: usize = 0;
            while (col + 8 <= n) : (col += 8) {
                for (sums[col..][0..8], other[col..][0..8]) |*sum, y| sum.* += x * y;
            }
            while (col < n) : (col += 1) sums[col] += x * other[col];
        }
        for (sums, 0..) |sum, col| total += sum ^ col;
    }
    return total;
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
