const std = @import("std");
const linux = std.os.linux;

fn solve(n: u64) u64 {
    const size: u64 = 1048576;
    const following = std.heap.page_allocator.alloc(u64, size) catch unreachable;
    @memset(following, 0);
    var i: u64 = 0;
    while (i < size) {
        following[i] = i;
        i += 1;
    }
    var seed: u64 = 42;
    i = size - 1;
    while (i > 0) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        const j: u64 = seed % i;
        const t: u64 = following[i];
        following[i] = following[j];
        following[j] = t;
        i -= 1;
    }
    var at: u64 = 0;
    var total: u64 = 0;
    var steps: u64 = 0;
    while (steps < n) {
        at = following[at];
        total += at;
        steps += 1;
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
