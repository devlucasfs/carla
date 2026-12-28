const std = @import("std");
const linux = std.os.linux;

const lanes = 4;

// Four points of a row at a time: one that left keeps its count
fn escape(cx: [lanes]f64, cy: f64) u64 {
    var x: [lanes]f64 = @splat(0);
    var y: [lanes]f64 = @splat(0);
    var inside: [lanes]u64 = @splat(1);
    var count: [lanes]u64 = @splat(0);
    for (0..200) |_| {
        var some: u64 = 0;
        for (0..lanes) |k| {
            const xx = x[k] * x[k];
            const yy = y[k] * y[k];
            inside[k] = if (xx + yy > 4) 0 else inside[k];
            count[k] += inside[k];
            some |= inside[k];
            y[k] = 2 * x[k] * y[k] + cy;
            x[k] = xx - yy + cx[k];
        }
        if (some == 0) break;
    }
    var total: u64 = 0;
    for (count) |c| total += c;
    return total;
}

fn alone(cx: f64, cy: f64) u64 {
    var x: f64 = 0;
    var y: f64 = 0;
    for (0..200) |count| {
        const xx = x * x;
        const yy = y * y;
        if (xx + yy > 4) return count;
        y = 2 * x * y + cy;
        x = xx - yy + cx;
    }
    return 200;
}

fn place(col: usize, size: f64) f64 {
    return @as(f64, @floatFromInt(col)) * 3 / size - 2;
}

fn solve(n: u64) u64 {
    const size: f64 = @floatFromInt(n);
    var total: u64 = 0;
    for (0..n) |row| {
        const cy = @as(f64, @floatFromInt(row)) * 2 / size - 1;
        var col: usize = 0;
        while (col + lanes <= n) : (col += lanes) {
            var cx: [lanes]f64 = undefined;
            for (&cx, 0..) |*c, k| c.* = place(col + k, size);
            total += escape(cx, cy);
        }
        while (col < n) : (col += 1) total += alone(place(col, size), cy);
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
