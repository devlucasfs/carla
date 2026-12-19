const std = @import("std");
const linux = std.os.linux;

fn step(now: []u8, after: []u8, side: u64) void {
    var y: u64 = 1;
    while (y < side - 1) {
        var x: u64 = 1;
        while (x < side - 1) {
            const at: u64 = y * side + x;
            const around: u64 = @as(u64, now[at - side - 1]) + @as(u64, now[at - side]) + @as(u64, now[at - side + 1]) + @as(u64, now[at - 1]) + @as(u64, now[at + 1]) + @as(u64, now[at + side - 1]) + @as(u64, now[at + side]) + @as(u64, now[at + side + 1]);
            if (around == 3 or (around == 2 and @as(u64, now[at]) == 1)) {
                after[at] = 1;
            } else {
                after[at] = 0;
            }
            x += 1;
        }
        y += 1;
    }
}

fn solve(n: u64) u64 {
    const side: u64 = 512;
    const a = std.heap.page_allocator.alloc(u8, side * side) catch unreachable;
    @memset(a, 0);
    const b = std.heap.page_allocator.alloc(u8, side * side) catch unreachable;
    @memset(b, 0);
    var seed: u64 = 42;
    var i: u64 = 0;
    while (i < side * side) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        a[i] = @truncate((seed >> 16) & 1);
        i += 1;
    }
    var generation: u64 = 0;
    while (generation < n) {
        step(a, b, side);
        step(b, a, side);
        generation += 1;
    }
    var alive: u64 = 0;
    i = 0;
    while (i < side * side) {
        alive += @as(u64, a[i]);
        i += 1;
    }
    return alive;
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
