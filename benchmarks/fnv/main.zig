const std = @import("std");
const linux = std.os.linux;

fn hash_bytes(data: []u8, size: u64, seed: u64) u64 {
    var h: u64 = seed;
    var i: u64 = 0;
    while (i < size) {
        h = (h ^ @as(u64, data[i])) *% 1099511628211;
        i += 1;
    }
    return h;
}

fn solve(n: u64) u64 {
    const size: u64 = 1048576;
    const data = std.heap.page_allocator.alloc(u8, size) catch unreachable;
    @memset(data, 0);
    var seed: u64 = 42;
    var i: u64 = 0;
    while (i < size) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        data[i] = @truncate((seed >> 16) & 255);
        i += 1;
    }
    var h: u64 = 1469598103934665603;
    var rounds: u64 = 0;
    while (rounds < n) {
        h = hash_bytes(data, size, h);
        rounds += 1;
    }
    return h >> 1;
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
