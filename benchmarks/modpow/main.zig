const std = @import("std");
const linux = std.os.linux;

const lanes = 8;
const modulus = 1000003;

// Eight powers at a time: none of them waits for the others
fn powers(base: [lanes]u64, exponent: u64) u64 {
    var b = base;
    var result: [lanes]u64 = @splat(1);
    for (&b) |*x| x.* %= modulus;
    var e = exponent;
    while (e > 0) : (e >>= 1) {
        if (e & 1 == 1) for (&result, b) |*r, x| {
            r.* = r.* * x % modulus;
        };
        for (&b) |*x| x.* = x.* * x.* % modulus;
    }
    var total: u64 = 0;
    for (result) |r| total += r;
    return total;
}

fn solve(n: u64) u64 {
    var total: u64 = 0;
    var i: u64 = 1;
    while (i <= n) : (i += lanes) {
        var b: [lanes]u64 = undefined; // what is after `n` is 0, and so is its power
        for (&b, 0..) |*x, k| x.* = if (i + k <= n) i + k else 0;
        total += powers(b, 1000001);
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
