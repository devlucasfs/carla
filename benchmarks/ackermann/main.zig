const std = @import("std");
const linux = std.os.linux;

fn ackermann(m: u64, x: u64) u64 {
    if (m == 0) {
        return x + 1;
    }
    if (x == 0) {
        return ackermann(m - 1, 1);
    }
    return ackermann(m - 1, ackermann(m, x - 1));
}

fn solve(n: u64) u64 {
    return ackermann(3, n);
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
