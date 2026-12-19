const std = @import("std");
const linux = std.os.linux;

fn solve(n: u64) u64 {
    const best = std.heap.page_allocator.alloc(u64, n + 1) catch unreachable;
    @memset(best, 0);
    var seed: u64 = 42;
    var item: u64 = 0;
    while (item < 200) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        const weight: u64 = (seed >> 16) % 100 + 1;
        seed = (seed * 1103515245 + 12345) % 2147483648;
        const value: u64 = (seed >> 16) % 1000;
        var c: u64 = n;
        while (c >= weight) {
            const candidate: u64 = best[c - weight] + value;
            if (candidate > best[c]) {
                best[c] = candidate;
            }
            c -= 1;
        }
        item += 1;
    }
    return best[n];
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
