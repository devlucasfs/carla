const std = @import("std");
const linux = std.os.linux;

const Slot = struct { key: u64 = 0, count: u64 = 0 };

fn slotOf(slots: []Slot, key: u64) *Slot {
    const mask = slots.len - 1;
    var at = (key * 2654435769 >> 15) & mask;
    while (slots[at].key != 0 and slots[at].key != key) at = (at + 1) & mask;
    return &slots[at];
}

fn solve(n: u64) u64 {
    const slots = std.heap.page_allocator.alloc(Slot, 1048576) catch unreachable;
    @memset(slots, .{});
    var seed: u64 = 42;
    for (0..n) |_| {
        const key = (next(&seed) >> 8) % 500000 + 1;
        const slot = slotOf(slots, key);
        slot.key = key;
        slot.count += 1;
    }
    var total: u64 = 0;
    for (slots) |s| total += s.count * s.count;
    return total;
}

fn next(seed: *u64) u64 {
    seed.* = (seed.* * 1103515245 + 12345) % 2147483648;
    return seed.*;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
