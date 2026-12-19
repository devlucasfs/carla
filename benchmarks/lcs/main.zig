const std = @import("std");
const linux = std.os.linux;

fn solve(n: u64) u64 {
    const a = std.heap.page_allocator.alloc(u8, n + 1) catch unreachable;
    @memset(a, 0);
    const b = std.heap.page_allocator.alloc(u8, n + 1) catch unreachable;
    @memset(b, 0);
    var seed: u64 = 42;
    var i: u64 = 0;
    while (i < n) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        a[i] = @truncate((seed >> 16) & 3);
        seed = (seed * 1103515245 + 12345) % 2147483648;
        b[i] = @truncate((seed >> 16) & 3);
        i += 1;
    }
    const row = std.heap.page_allocator.alloc(u64, n + 1) catch unreachable;
    @memset(row, 0);
    i = 0;
    while (i < n) {
        var diagonal: u64 = 0;
        var j: u64 = 0;
        while (j < n) {
            const above: u64 = row[j + 1];
            if (@as(u64, a[i]) == @as(u64, b[j])) {
                row[j + 1] = diagonal + 1;
            } else {
                if (row[j] > above) {
                    row[j + 1] = row[j];
                }
            }
            diagonal = above;
            j += 1;
        }
        i += 1;
    }
    return row[n];
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
