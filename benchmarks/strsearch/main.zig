const std = @import("std");
const linux = std.os.linux;

fn count_matches(text: []u8, size: u64, pattern: []u8, length: u64) u64 {
    var count: u64 = 0;
    var i: u64 = 0;
    while (i + length <= size) {
        var j: u64 = 0;
        while (j < length and @as(u64, text[i + j]) == @as(u64, pattern[j])) {
            j += 1;
        }
        if (j == length) {
            count += 1;
        }
        i += 1;
    }
    return count;
}

fn solve(n: u64) u64 {
    const size: u64 = 1048576;
    const text = std.heap.page_allocator.alloc(u8, size) catch unreachable;
    @memset(text, 0);
    var seed: u64 = 42;
    var i: u64 = 0;
    while (i < size) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        text[i] = @truncate(((seed >> 16) & 1) + 97);
        i += 1;
    }
    const length: u64 = 12;
    const pattern = std.heap.page_allocator.alloc(u8, length) catch unreachable;
    @memset(pattern, 0);
    var total: u64 = 0;
    var rounds: u64 = 0;
    while (rounds < n) {
        i = 0;
        while (i < length) {
            pattern[i] = @truncate(@as(u64, text[rounds * 1000 + i]));
            i += 1;
        }
        total += count_matches(text, size, pattern, length);
        rounds += 1;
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
