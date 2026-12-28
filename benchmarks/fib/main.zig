const std = @import("std");
const linux = std.os.linux;

// The second call is a loop, and a call that would only answer isn't made
fn solve(from: u64) u64 {
    var n = from;
    var total: u64 = 0;
    while (n >= 2) : (n -= 2) total += if (n - 1 < 2) n - 1 else solve(n - 1);
    return total + n;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
