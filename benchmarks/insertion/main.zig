const std = @import("std");
const linux = std.os.linux;

fn insertion_sort(a: []u64, size: u64) void {
    var i: u64 = 1;
    while (i < size) {
        const x: u64 = a[i];
        var j: u64 = i;
        while (j > 0 and a[j - 1] > x) {
            a[j] = a[j - 1];
            j -= 1;
        }
        a[j] = x;
        i += 1;
    }
}

fn fill(a: []u64, size: u64) void {
    var seed: u64 = 42;
    var i: u64 = 0;
    while (i < size) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        a[i] = seed;
        i += 1;
    }
}

fn digest(a: []u64, size: u64) u64 {
    var h: u64 = 0;
    var i: u64 = 0;
    while (i < size) {
        h = (h * 31 + a[i]) % 1000000007;
        i += 1;
    }
    return h;
}

fn solve(n: u64) u64 {
    const a = std.heap.page_allocator.alloc(u64, n) catch unreachable;
    @memset(a, 0);
    fill(a, n);
    insertion_sort(a, n);
    return digest(a, n);
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
