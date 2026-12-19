const std = @import("std");
const linux = std.os.linux;

fn quicksort(a: []u64, low: u64, high: u64) void {
    if (low < high) {
        const pivot: u64 = a[(low + high) / 2];
        var i: u64 = low;
        var j: u64 = high;
        while (i <= j) {
            while (a[i] < pivot) {
                i += 1;
            }
            while (a[j] > pivot) {
                j -= 1;
            }
            if (i <= j) {
                const t: u64 = a[i];
                a[i] = a[j];
                a[j] = t;
                i += 1;
                j -= 1;
            }
        }
        quicksort(a, low, j);
        quicksort(a, i, high);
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
    const a = std.heap.page_allocator.alloc(u64, n + 2) catch unreachable;
    @memset(a, 0);
    fill(a, n + 2);
    a[0] = 0;
    quicksort(a, 1, n);
    return digest(a, n + 1);
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
