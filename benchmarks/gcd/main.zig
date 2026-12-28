const std = @import("std");
const linux = std.os.linux;

const lanes = 8;

// Eight pairs at a time: one that is ready stays as it is
fn gcds(i: u64, j: u64) u64 {
    var a: [lanes]f32 = @splat(@floatFromInt(i));
    var b: [lanes]f32 = undefined;
    for (&b, 0..) |*x, k| x.* = @floatFromInt(j + k);
    while (true) {
        var again: u32 = 0;
        for (0..lanes) |k| {
            const x = a[k];
            const y = b[k];
            const by: f32 = if (y != 0) y else 1;
            const near = (x / by + 8388608) - 8388608; // the nearest whole number
            const over = x - near * by;
            const rest = if (over < 0) over + by else over;
            a[k] = if (y != 0) y else x;
            const left: f32 = if (y != 0) rest else 0;
            b[k] = left;
            again += @intFromBool(left != 0);
        }
        if (again == 0) break;
    }
    var total: u64 = 0;
    for (a) |x| total += @intFromFloat(x);
    return total;
}

fn gcd(first: u64, second: u64) u64 {
    var a = first;
    var b = second;
    while (b != 0) {
        const rest = a % b;
        a = b;
        b = rest;
    }
    return a;
}

fn solve(n: u64) u64 {
    if (n >= 1 << 22) @panic("too big for a f32");
    var total: u64 = 0;
    var i: u64 = 1;
    while (i <= n) : (i += 1) {
        var j: u64 = 1;
        while (j + lanes <= n + 1) : (j += lanes) total += gcds(i, j);
        while (j <= n) : (j += 1) total += gcd(i, j);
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
