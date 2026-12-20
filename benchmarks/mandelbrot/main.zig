const std = @import("std");
const linux = std.os.linux;

fn escape(cx: f64, cy: f64) u64 {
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

fn solve(n: u64) u64 {
    const size: f64 = @floatFromInt(n);
    var total: u64 = 0;
    for (0..n) |row| {
        const cy = @as(f64, @floatFromInt(row)) * 2 / size - 1;
        for (0..n) |col| {
            total += escape(@as(f64, @floatFromInt(col)) * 3 / size - 2, cy);
        }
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
