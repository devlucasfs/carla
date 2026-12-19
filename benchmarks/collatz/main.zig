const std = @import("std");
const linux = std.os.linux;

fn solve(n: u64) u64 {
    var best: u64 = 0;
    var i: u64 = 1;
    while (i <= n) : (i += 1) {
        var x = i;
        var steps: u64 = 0;
        while (x != 1) {
            if (x % 2 == 0) {
                x = x / 2;
            } else {
                x = x * 3 + 1;
            }
            steps += 1;
        }
        if (steps > best) best = steps;
    }
    return best;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
