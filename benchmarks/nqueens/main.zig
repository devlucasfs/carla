const std = @import("std");
const linux = std.os.linux;

// A place without free columns has no call
fn place(open: u64, cols: u64, left: u64, right: u64, full: u64) u64 {
    var count: u64 = 0;
    var free = open;
    while (free != 0) {
        const bit = free & (0 -% free);
        free ^= bit;
        const c = cols | bit;
        const l = (left | bit) << 1;
        const r = (right | bit) >> 1;
        const next = full & ~(c | l | r);
        if (next != 0) {
            count += place(next, c, l, r, full);
        } else if (c == full) {
            count += 1;
        }
    }
    return count;
}

fn solve(n: u64) u64 {
    const full = (@as(u64, 1) << @intCast(n)) - 1;
    return place(full, 0, 0, 0, full);
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
