const std = @import("std");
const linux = std.os.linux;

const lanes = 8;

// Eight divisors at a time. One that is after the root changes nothing: `x` would have a smaller one too
fn isPrime(x: u64) bool {
    if (x < 19) return x != 9 and x != 15;
    const all: f64 = @floatFromInt(x);
    var d = [lanes]f64{ 3, 5, 7, 9, 11, 13, 15, 17 };
    while (d[0] * d[0] <= all) {
        var whole: u32 = 0;
        for (&d) |*by| {
            const q: i32 = @intFromFloat(all / by.*);
            whole += @intFromBool(@as(f64, @floatFromInt(q)) * by.* == all);
            by.* += 2 * lanes;
        }
        if (whole != 0) return false;
    }
    return true;
}

fn solve(n: u64) u64 {
    if (n >= 1 << 31) @panic("too big for an i32");
    var count: u64 = 1;
    var i: u64 = 3;
    while (i <= n) : (i += 2) count += @intFromBool(isPrime(i));
    return count;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
