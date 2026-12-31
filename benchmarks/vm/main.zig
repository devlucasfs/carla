const std = @import("std");
const linux = std.os.linux;

const Code = struct { op: u64, a: u64, b: u64, to: u64 = 0 };

fn execute(code: []const Code, r: []u64) u64 {
    var at: u64 = 0;
    while (true) {
        const now = &code[at];
        const a = now.a;
        const b = now.b;
        at += 1;
        switch (now.op) {
            0 => return r[a],
            1 => r[a] = r[b],
            2 => r[a] +%= r[b],
            3 => r[a] *%= r[b],
            4 => r[a] ^= r[b],
            5 => r[a] >>= @truncate(r[b]),
            else => if (r[a] < r[b]) {
                at = now.to;
            },
        }
    }
}

fn solve(n: u64) u64 {
    const code = std.heap.page_allocator.dupe(Code, &.{
        .{ .op = 3, .a = 2, .b = 4 }, .{ .op = 2, .a = 2, .b = 0 }, .{ .op = 1, .a = 5, .b = 2 }, .{ .op = 5, .a = 5, .b = 6 },
        .{ .op = 4, .a = 2, .b = 5 }, .{ .op = 2, .a = 0, .b = 3 }, .{ .op = 6, .a = 0, .b = 1 }, .{ .op = 0, .a = 2, .b = 0 },
    }) catch unreachable;
    var r = [_]u64{ 0, n, 0, 1, 31, 0, 13, 0 };
    return execute(code, &r);
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
