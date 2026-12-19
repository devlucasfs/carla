const std = @import("std");
const linux = std.os.linux;

fn lower_bound(a: []u64, size: u64, x: u64) u64 {
    var low: u64 = 0;
    var high: u64 = size;
    while (low < high) {
        const middle: u64 = (low + high) / 2;
        if (a[middle] < x) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    return low;
}

fn solve(n: u64) u64 {
    const size: u64 = 1048576;
    const a = std.heap.page_allocator.alloc(u64, size) catch unreachable;
    @memset(a, 0);
    var i: u64 = 0;
    while (i < size) {
        a[i] = i * 2048;
        i += 1;
    }
    var total: u64 = 0;
    var seed: u64 = 42;
    i = 0;
    while (i < n) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        total += lower_bound(a, size, seed);
        i += 1;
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
