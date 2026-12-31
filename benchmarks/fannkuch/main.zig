const std = @import("std");
const linux = std.os.linux;

fn array(comptime T: type, n: usize) []T {
    const a = std.heap.page_allocator.alloc(T, n) catch unreachable;
    @memset(a, 0);
    return a;
}

fn flips_of(p: []u64) u64 {
    var flips: u64 = 0;
    while (p[0] != 0) {
        var low: u64 = 0;
        var high: u64 = p[0];
        while (low < high) {
            std.mem.swap(u64, &p[low], &p[high]);
            low += 1;
            high -= 1;
        }
        flips += 1;
    }
    return flips;
}

fn solve(n: u64) u64 {
    const now = array(u64, n);
    const turned = array(u64, n);
    const count = array(u64, n);
    for (now, 0..) |*x, i| x.* = i;
    var total: u64 = 0;
    var most: u64 = 0;
    var r = n;
    while (true) {
        while (r > 1) : (r -= 1) count[r - 1] = r;
        @memcpy(turned, now);
        const flips = flips_of(turned);
        total += flips;
        most = @max(most, flips);
        while (true) {
            if (r == n) return total * 1000 + most;
            const first = now[0];
            for (0..r) |i| now[i] = now[i + 1];
            now[r] = first;
            count[r] -= 1;
            if (count[r] > 0) break;
            r += 1;
        }
    }
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
