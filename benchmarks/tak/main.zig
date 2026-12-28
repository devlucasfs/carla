const std = @import("std");
const linux = std.os.linux;

// The last call is a loop, and a call that would only answer isn't made
inline fn ask(x: u64, y: u64, z: u64) u64 {
    return if (y >= x) z else takeuchi(x, y, z);
}

fn takeuchi(first: u64, second: u64, third: u64) u64 {
    var x = first;
    var y = second;
    var z = third;
    while (y < x) {
        const a = ask(x - 1, y, z);
        const b = ask(y - 1, z, x);
        const c = ask(z - 1, x, y);
        x = a;
        y = b;
        z = c;
    }
    return z;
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
