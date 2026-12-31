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

fn squeeze(text: []const u8, last: *[65536]u32) u64 {
    var h: u64 = 0;
    var i: u64 = 0;
    while (i + 4 <= text.len) {
        const four: u64 = std.mem.readInt(u32, text[i..][0..4], .little);
        const slot = four * 2654435761 >> 16 & 65535;
        const before: u64 = last[slot];
        last[slot] = @intCast(i + 1);
        var length: u64 = 0;
        if (before > 0) {
            const start = before - 1;
            while (i + length < text.len and text[start + length] == text[i + length]) length += 1;
        }
        if (length >= 4) {
            h = (h * 31 + length * 65536 + i - before) % 1000000007;
            i += length;
        } else {
            h = (h * 31 + text[i]) % 1000000007;
            i += 1;
        }
    }
    return h;
}

fn solve(n: u64) u64 {
    const text = array(u8, 1048576);
    var seed: u64 = 42;
    var i: u64 = 0;
    while (i < text.len) {
        seed = next(seed);
        const word = seed >> 16 & 255;
        var k: u64 = 0;
        while (k < 3 + word % 6 and i < text.len) : (k += 1) {
            text[i] = @intCast(97 + (word * 7 + k * k * 5) % 26);
            i += 1;
        }
        if (i < text.len) {
            text[i] = 32;
            i += 1;
        }
    }
    var last: [65536]u32 = undefined;
    var total: u64 = 0;
    for (0..n) |turn| {
        text[turn * 100] = 33;
        @memset(&last, 0);
        total += squeeze(text, &last);
    }
    return total;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
