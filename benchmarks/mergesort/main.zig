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

fn merge(left: []const u64, right: []const u64, to: []u64) void {
    var i: usize = 0;
    var j: usize = 0;
    var k: usize = 0;
    while (i < left.len and j < right.len) : (k += 1) {
        const a = left[i];
        const b = right[j];
        to[k] = if (b < a) b else a;
        j += @intFromBool(b < a);
        i += @intFromBool(b >= a);
    }
    const rest = k + left.len - i;
    @memcpy(to[k..rest], left[i..]);
    @memcpy(to[rest..], right[j..]);
}

fn solve(n: u64) u64 {
    var a = array(u64, n);
    var b = array(u64, n);
    var seed: u64 = 42;
    for (a) |*x| {
        seed = next(seed);
        x.* = seed;
    }
    var width: u64 = 1;
    while (width < n) : (width *= 2) {
        var i: u64 = 0;
        while (i < n) : (i += width * 2) {
            const middle = @min(i + width, n);
            const end = @min(i + width * 2, n);
            merge(a[i..middle], a[middle..end], b[i..end]);
        }
        std.mem.swap([]u64, &a, &b);
    }
    var h: u64 = 0;
    for (a) |x| h = (h * 31 + x) % 1000000007;
    return h;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
