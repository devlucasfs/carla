const std = @import("std");
const linux = std.os.linux;

// The tail calls are a loop, and one level of the recursion is inside each call
fn ackermann(first: u64, second: u64) u64 {
    var m = first;
    var x = second;
    while (m > 0) : (m -= 1) {
        if (x == 0) {
            x = 1;
            continue;
        }
        x -= 1;
        var k = m;
        while (k > 0) : (k -= 1) x = if (x == 0) 1 else ackermann(k, x - 1);
        x += 1;
    }
    return x + 1;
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
