const std = @import("std");
const linux = std.os.linux;

fn slot_of(keys: []u64, mask: u64, key: u64) u64 {
    var at: u64 = ((key * 2654435769) >> 15) & mask;
    while (keys[at] != 0 and keys[at] != key) {
        at = (at + 1) & mask;
    }
    return at;
}

fn solve(n: u64) u64 {
    const size: u64 = 1048576;
    const keys = std.heap.page_allocator.alloc(u64, size) catch unreachable;
    @memset(keys, 0);
    const counts = std.heap.page_allocator.alloc(u64, size) catch unreachable;
    @memset(counts, 0);
    var seed: u64 = 42;
    var i: u64 = 0;
    while (i < n) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        const key: u64 = (seed >> 8) % 500000 + 1;
        const at: u64 = slot_of(keys, size - 1, key);
        keys[at] = key;
        counts[at] = counts[at] + 1;
        i += 1;
    }
    var total: u64 = 0;
    i = 0;
    while (i < size) {
        total += counts[i] * counts[i];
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
