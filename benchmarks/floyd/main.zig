const std = @import("std");
const linux = std.os.linux;

fn solve(n: u64) u64 {
    const dist = std.heap.page_allocator.alloc(u64, n * n) catch unreachable;
    @memset(dist, 0);
    var seed: u64 = 42;
    var i: u64 = 0;
    while (i < n * n) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        dist[i] = (seed >> 16) % 10000 + 1;
        i += 1;
    }
    var k: u64 = 0;
    while (k < n) {
        i = 0;
        while (i < n) {
            const first: u64 = dist[i * n + k];
            var j: u64 = 0;
            while (j < n) {
                const through: u64 = first + dist[k * n + j];
                if (through < dist[i * n + j]) {
                    dist[i * n + j] = through;
                }
                j += 1;
            }
            i += 1;
        }
        k += 1;
    }
    var total: u64 = 0;
    i = 0;
    while (i < n * n) {
        total += dist[i];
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
