const std = @import("std");
const linux = std.os.linux;

const lanes = 4;

// The odd number after x, and how many steps away: x * 3 + 1, and all of its halves at once
inline fn step(x: *u64, steps: *u64) void {
    const y = x.* * 3 + 1;
    const zeros = @ctz(y);
    x.* = y >> @intCast(zeros);
    steps.* += @as(u64, zeros) + 1;
}

inline fn first(i: u64, x: *u64, steps: *u64) void {
    x.* = i >> @intCast(@ctz(i));
    steps.* = @ctz(i);
}

fn alone(i: u64) u64 {
    var x: u64 = undefined;
    var steps: u64 = undefined;
    first(i, &x, &steps);
    while (x != 1) step(&x, &steps);
    return steps;
}

// Four numbers at a time: one that gets to 1 gives its place to the next number
fn solve(n: u64) u64 {
    var best: u64 = 0;
    var i: u64 = 1;
    if (n < lanes) {
        while (i <= n) : (i += 1) best = @max(best, alone(i));
        return best;
    }
    var xs: [lanes]u64 = undefined;
    var steps: [lanes]u64 = undefined;
    for (&xs, &steps) |*x, *s| {
        first(i, x, s);
        i += 1;
    }
    all: while (true) {
        inline for (0..lanes) |k| {
            while (xs[k] == 1) {
                best = @max(best, steps[k]);
                if (i > n) break :all;
                first(i, &xs[k], &steps[k]);
                i += 1;
            }
            step(&xs[k], &steps[k]);
        }
    }
    for (&xs, &steps) |*x, *s| {
        while (x.* != 1) step(x, s);
        best = @max(best, s.*);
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
