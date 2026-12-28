const std = @import("std");
const linux = std.os.linux;

const lanes = 4;

fn cell(i: u64, j: u64) f64 {
    return 1 / @as(f64, @floatFromInt((i + j) * (i + j + 1) / 2 + i + 1));
}

// Four sums at a time, each one in its order
fn times(comptime turned: bool, v: []const f64, out: []f64) void {
    var i: usize = 0;
    while (i < out.len) : (i += lanes) {
        var sums: [lanes]f64 = @splat(0);
        for (v, 0..) |x, j| {
            for (&sums, 0..) |*sum, k| sum.* += (if (turned) cell(j, i + k) else cell(i + k, j)) * x;
        }
        const many = @min(lanes, out.len - i);
        @memcpy(out[i..][0..many], sums[0..many]);
    }
}

fn solve(n: u64) i64 {
    const u = std.heap.page_allocator.alloc(f64, n) catch unreachable;
    const v = std.heap.page_allocator.alloc(f64, n) catch unreachable;
    const t = std.heap.page_allocator.alloc(f64, n) catch unreachable;
    @memset(u, 1);

    for (0..10) |_| {
        times(false, u, t);
        times(true, t, v);
        times(false, v, t);
        times(true, t, u);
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
