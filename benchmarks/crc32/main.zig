const std = @import("std");
const linux = std.os.linux;

fn checksum(table: []u64, data: []u8, size: u64, seed: u64) u64 {
    var crc: u64 = seed;
    var i: u64 = 0;
    while (i < size) {
        crc = table[(crc ^ @as(u64, data[i])) & 255] ^ (crc >> 8);
        i += 1;
    }
    return crc;
}

fn solve(n: u64) u64 {
    const table = std.heap.page_allocator.alloc(u64, 256) catch unreachable;
    @memset(table, 0);
    var i: u64 = 0;
    while (i < 256) {
        var value: u64 = i;
        var bit: u64 = 0;
        while (bit < 8) {
            if ((value & 1) == 1) {
                value = (value >> 1) ^ 3988292384;
            } else {
                value = value >> 1;
            }
            bit += 1;
        }
        table[i] = value;
        i += 1;
    }
    const size: u64 = 1048576;
    const data = std.heap.page_allocator.alloc(u8, size) catch unreachable;
    @memset(data, 0);
    var seed: u64 = 42;
    i = 0;
    while (i < size) {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        data[i] = @truncate((seed >> 16) & 255);
        i += 1;
    }
    var crc: u64 = 4294967295;
    var rounds: u64 = 0;
    while (rounds < n) {
        crc = checksum(table, data, size, crc);
        rounds += 1;
    }
    return crc;
}
pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
