const std = @import("std");
const linux = std.os.linux;

fn gcd(first: u64, second: u64) u64 {
    var a: u64 = first;
    var b: u64 = second;
    while (b != 0) {
        const rest: u64 = a % b;
        a = b;
        b = rest;
    }
    return a;
}

fn solve(n: u64) u64 {
    var total: u64 = 0;
    var i: u64 = 1;
    while (i <= n) {
        var j: u64 = 1;
        while (j <= n) {
            total += gcd(i, j);
            j += 1;
        }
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
