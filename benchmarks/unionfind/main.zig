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

fn find(parent: []u32, from: u32) u32 {
    var x = from;
    while (parent[x] != x) {
        const up = parent[parent[x]];
        parent[x] = up;
        x = up;
    }
    return x;
}

fn solve(n: u64) u64 {
    const parent = array(u32, n);
    const size = array(u32, n);
    for (parent, size, 0..) |*p, *s, i| {
        p.* = @intCast(i);
        s.* = 1;
    }
    var seed: u64 = 42;
    var groups = n;
    var biggest: u32 = 1;
    for (0..n) |_| {
        seed = next(seed);
        var a = find(parent, @intCast((seed >> 4) % n));
        seed = next(seed);
        var b = find(parent, @intCast((seed >> 4) % n));
        if (a != b) {
            if (size[a] < size[b]) std.mem.swap(u32, &a, &b);
            parent[b] = a;
            size[a] += size[b];
            biggest = @max(biggest, size[a]);
            groups -= 1;
        }
    }
    return groups * 10 + biggest % 10;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
