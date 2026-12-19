const std = @import("std");
const linux = std.os.linux;

fn solve(n: u64) u64 {
    if (n < 2) return n;
    return solve(n - 1) + solve(n - 2);
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
