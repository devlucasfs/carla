const std = @import("std");
const linux = std.os.linux;

fn takeuchi(x: u64, y: u64, z: u64) u64 {
    if (y >= x) {
        return z;
    }
    return takeuchi(takeuchi(x - 1, y, z), takeuchi(y - 1, z, x), takeuchi(z - 1, x, y));
}

fn solve(n: u64) u64 {
    return takeuchi(n * 3 + 50, n * 2 + 50, n + 50);
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
