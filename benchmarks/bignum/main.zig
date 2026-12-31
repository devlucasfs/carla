const std = @import("std");
const linux = std.os.linux;

fn array(comptime T: type, n: usize) []T {
    const a = std.heap.page_allocator.alloc(T, n) catch unreachable;
    @memset(a, 0);
    return a;
}

fn solve(n: u64) u64 {
    const digits = array(u64, n + 8);
    digits[0] = 1;
    var used: u64 = 1;
    for (2..n + 1) |x| {
        var carry: u64 = 0;
        for (digits[0..used]) |*digit| {
            const value = digit.* * x + carry;
            carry = value / 1000000000;
            digit.* = value % 1000000000;
        }
        if (carry > 0) {
            digits[used] = carry;
            used += 1;
        }
    }
    var h = used;
    for (digits[0..used]) |x| h = (h * 31 + x) % 1000000007;
    return h;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
