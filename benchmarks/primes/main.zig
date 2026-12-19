const std = @import("std");
const linux = std.os.linux;

fn is_prime(x: u64) u64 {
    var d: u64 = 3;
    while (d * d <= x) {
        if (x % d == 0) {
            return 0;
        }
        d += 2;
    }
    return 1;
}

fn solve(n: u64) u64 {
    var count: u64 = 1;
    var i: u64 = 3;
    while (i <= n) {
        count += is_prime(i);
        i += 2;
    }
    return count;
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
