const std = @import("std");
const linux = std.os.linux;

fn place(full: u64, cols: u64, left: u64, right: u64) u64 {
    if (cols == full) {
        return 1;
    }
    var count: u64 = 0;
    var free: u64 = full ^ (full & (cols | left | right));
    while (free != 0) {
        const bit: u64 = free ^ (free & (free - 1));
        free = free ^ bit;
        count += place(full, cols | bit, ((left | bit) << 1) & full, (right | bit) >> 1);
    }
    return count;
}

fn solve(n: u64) u64 {
    const full: u64 = (@as(u64, 1) << @intCast(n)) - 1;
    return place(full, 0, 0, 0);
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
