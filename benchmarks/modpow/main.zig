const std = @import("std");
const linux = std.os.linux;

fn power(base: u64, exponent: u64, modulus: u64) u64 {
    var result: u64 = 1;
    var b: u64 = base % modulus;
    var e: u64 = exponent;
    while (e > 0) {
        if ((e & 1) == 1) {
            result = (result * b) % modulus;
        }
        b = (b * b) % modulus;
        e = e >> 1;
    }
    return result;
}

fn solve(n: u64) u64 {
    var total: u64 = 0;
    var i: u64 = 1;
    while (i <= n) {
        total += power(i, 1000001, 1000003);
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
