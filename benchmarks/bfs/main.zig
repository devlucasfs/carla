const std = @import("std");
const linux = std.os.linux;

fn next(seed: u64) u64 {
    return (seed * 1103515245 + 12345) % 2147483648;
}

fn array(comptime T: type, n: usize) []T {
    const a = std.heap.page_allocator.alloc(T, n) catch unreachable;
    @memset(a, 0);
    return a;
}

fn solve(n: u64) u64 {
    const width = n + 2;
    const far = array(u32, width * width);
    const queue = array(u32, width * width);
    var seed: u64 = 42;
    for (1..n + 1) |y| {
        for (far[y * width + 1 ..][0..n]) |*cell| {
            seed = next(seed);
            cell.* = if ((seed >> 16) % 5 == 0) 0 else 1;
        }
    }
    const start = width + 1;
    far[start] = 2;
    queue[0] = @intCast(start);
    var head: u64 = 0;
    var tail: u64 = 1;
    var total: u64 = 0;
    while (head < tail) {
        const at: u64 = queue[head];
        head += 1;
        const away = far[at];
        total += away - 2;
        for ([_]u64{ at - width, at - 1, at + 1, at + width }) |to| {
            if (far[to] == 1) {
                far[to] = away + 1;
                queue[tail] = @intCast(to);
                tail += 1;
            }
        }
    }
    return total * 10 + tail % 10;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
