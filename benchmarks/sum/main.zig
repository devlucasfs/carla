const std = @import("std");
const linux = std.os.linux;

const lanes = 16;

// 16 totals at a time: none of them waits for the others
fn sum_of(a: []u64, size: u64) u64 {
    var totals: [lanes]u64 = @splat(0);
    var i: usize = 0;
    while (i + lanes <= size) : (i += lanes) {
        for (&totals, a[i..][0..lanes]) |*total, x| total.* += x;
    }
    var all: u64 = 0;
    for (totals) |total| all += total;
    while (i < size) : (i += 1) all += a[i];
    return all;
}

fn solve(n: u64) u64 {
    const size: u64 = 2048;
    const a = std.heap.page_allocator.alloc(u64, size) catch unreachable;
    @memset(a, 0);
    var total: u64 = 0;
    var rounds: u64 = 0;
    while (rounds < n) {
        a[rounds % size] = rounds;
        total += sum_of(a, size) % 1000;
        rounds += 1;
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
