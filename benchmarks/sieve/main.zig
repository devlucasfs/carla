const std = @import("std");
const linux = std.os.linux;

const block = 1 << 18;

// The same marks, a part of the array at a time, so that it's in the cache
fn solve(n: u64) u64 {
    const composite = array(u8, n + 1);
    const primes = array(u64, 65536); // up to the root of n
    const following = array(u64, 65536); // what each of them marks next
    var many: usize = 0;
    var i: u64 = 2;
    while (i * i <= n) : (i += 1) {
        if (composite[i] != 0) continue;
        var j = i * i;
        while (j * j <= n) : (j += i) composite[j] = 1;
        primes[many] = i;
        following[many] = i * i;
        many += 1;
    }
    var start: u64 = 0;
    while (start <= n) : (start += block) {
        const end = @min(start + block, n + 1);
        for (primes[0..many], following[0..many]) |p, *from| {
            var j = from.*;
            while (j < end) : (j += p) composite[j] = 1;
            from.* = j;
        }
    }
    var count: u64 = 0;
    for (composite[@min(2, n + 1)..]) |c| count += @intFromBool(c == 0);
    return count;
}

fn array(comptime T: type, n: usize) []T {
    const a = std.heap.page_allocator.alloc(T, n) catch unreachable;
    @memset(a, 0);
    return a;
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
