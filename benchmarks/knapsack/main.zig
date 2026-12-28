const std = @import("std");
const linux = std.os.linux;

const block = 1 << 14;

// An item only reads what is up to 100 places below, so in each part it starts a bit lower than the one before
fn item(best: []u64, from: usize, to: usize, weight: usize, value: u64) void {
    var c = to;
    while (c > @max(from, weight)) {
        c -= 1;
        best[c] = @max(best[c], best[c - weight] + value);
    }
}

// The array in parts that fit in the cache, from the highest: 20 items go through each one
fn solve(n: u64) u64 {
    const size = n + 1;
    const best = array(u64, size);
    var weights: [200]usize = undefined;
    var values: [200]u64 = undefined;
    var seed: u64 = 42;
    for (&weights, &values) |*w, *v| {
        w.* = (next(&seed) >> 16) % 100 + 1;
        v.* = (next(&seed) >> 16) % 1000;
    }
    var group: usize = 0;
    while (group < 200) : (group += 20) {
        var top = size;
        while (top > 0) {
            const start = top -| block;
            for (0..20) |k| {
                const from = if (start == 0) 0 else @min(start + 100 * k, size);
                const to = if (top == size) size else @min(top + 100 * k, size);
                item(best, from, to, weights[group + k], values[group + k]);
            }
            top = start;
        }
    }
    return best[n];
}

fn next(seed: *u64) u64 {
    seed.* = (seed.* * 1103515245 + 12345) % 2147483648;
    return seed.*;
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
