const std = @import("std");
const linux = std.os.linux;

fn cell(i: u64, j: u64) f64 {
    return 1 / @as(f64, @floatFromInt((i + j) * (i + j + 1) / 2 + i + 1));
}

fn times(v: []const f64, out: []f64) void {
    for (out, 0..) |*o, i| {
        var sum: f64 = 0;
        for (v, 0..) |x, j| sum += cell(i, j) * x;
        o.* = sum;
    }
}

fn timesTransposed(v: []const f64, out: []f64) void {
    for (out, 0..) |*o, i| {
        var sum: f64 = 0;
        for (v, 0..) |x, j| sum += cell(j, i) * x;
        o.* = sum;
    }
}

fn solve(n: u64) i64 {
    const u = std.heap.page_allocator.alloc(f64, n) catch unreachable;
    const v = std.heap.page_allocator.alloc(f64, n) catch unreachable;
    const t = std.heap.page_allocator.alloc(f64, n) catch unreachable;
    @memset(u, 1);

    for (0..10) |_| {
        times(u, t);
        timesTransposed(t, v);
        times(v, t);
        timesTransposed(t, u);
    }

    var uv: f64 = 0;
    var vv: f64 = 0;
    for (u, v) |a, b| {
        uv += a * b;
        vv += b * b;
    }
    return @intFromFloat(uv / vv * 1e15);
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
