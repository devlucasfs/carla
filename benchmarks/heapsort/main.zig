const std = @import("std");
const linux = std.os.linux;

fn sift_down(a: []u64, start: u64, size: u64) void {
    var root: u64 = start;
    const x: u64 = a[root];
    var child: u64 = root * 2 + 1;
    while (child < size) {
        if (child + 1 < size and a[child] < a[child + 1]) {
            child += 1;
        }
        if (a[child] <= x) {
            break;
        }
        a[root] = a[child];
        root = child;
        child = root * 2 + 1;
    }
    a[root] = x;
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
    var i: u64 = n / 2;
    while (i > 0) {
        i -= 1;
        sift_down(a, i, n);
    }
    var end: u64 = n;
    while (end > 1) {
        end -= 1;
        const t: u64 = a[0];
        a[0] = a[end];
        a[end] = t;
        sift_down(a, 0, end);
    }
    return digest(a, n);
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
