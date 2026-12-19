const std = @import("std");
const linux = std.os.linux;

fn solve(n: u64) u64 {
    const a = std.heap.page_allocator.alloc(u64, n * n) catch unreachable;
    const b = std.heap.page_allocator.alloc(u64, n * n) catch unreachable;
    for (0..n * n) |i| {
        a[i] = i % 7 + 1;
        b[i] = i % 5 + 1;
    }

    var total: u64 = 0;
    for (0..n) |row| {
        for (0..n) |col| {
            var sum: u64 = 0;
            for (0..n) |k| sum += a[row * n + k] * b[k * n + col];
            total += sum ^ col;
        }
    }
    return total;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
