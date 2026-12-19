const std = @import("std");
const linux = std.os.linux;

fn solve(n: u64) u64 {
    const composite = std.heap.page_allocator.alloc(u8, n + 1) catch unreachable;
    @memset(composite, 0);
    var count: u64 = 0;
    var i: u64 = 2;
    while (i <= n) : (i += 1) {
        if (composite[i] == 0) {
            count += 1;
            var j = i * i;
            while (j <= n) : (j += i) composite[j] = 1;
        }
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
