const std = @import("std");
const linux = std.os.linux;

fn next(seed: u64) u64 {
    return (seed * 1103515245 + 12345) % 2147483648;
}

const Node = struct { key: u64, left: u64, right: u64 };

fn solve(n: u64) u64 {
    const nodes = std.heap.page_allocator.alloc(Node, n + 2) catch unreachable;
    @memset(nodes, .{ .key = 0, .left = 0, .right = 0 });
    var seed = next(42);
    var used: u64 = 1;
    nodes[1].key = seed;
    for (1..n) |_| {
        seed = next(seed);
        var at: u64 = 1;
        while (true) {
            const node = &nodes[at];
            if (node.key == seed) break;
            const side = if (seed < node.key) &node.left else &node.right;
            at = side.*;
            if (at == 0) {
                used += 1;
                side.* = used;
                nodes[used].key = seed;
                break;
            }
        }
    }
    var total: u64 = 0;
    for (0..n) |_| {
        seed = next(seed);
        var at: u64 = 1;
        while (at != 0) {
            const node = &nodes[at];
            total += 1;
            if (node.key == seed) break;
            at = if (seed < node.key) node.left else node.right;
        }
    }
    return total + used;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
