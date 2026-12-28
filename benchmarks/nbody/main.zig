const std = @import("std");
const linux = std.os.linux;

fn root(x: f64) f64 {
    var r: f64 = if (x < 1) 1 else x;
    while (true) {
        const next = 0.5 * (r + x / r);
        if (next >= r) return r;
        r = next;
    }
}

const pairs = [10][2]usize{ .{ 0, 7 }, .{ 0, 14 }, .{ 0, 21 }, .{ 0, 28 }, .{ 7, 14 }, .{ 7, 21 }, .{ 7, 28 }, .{ 14, 21 }, .{ 14, 28 }, .{ 21, 28 } };

// The places don't change until the end of a step, so all the roots are made at the same time
fn roots(x: *const [12]f64) [12]f64 {
    var r: [12]f64 = undefined;
    for (&r, x) |*to, y| to.* = if (y < 1) 1 else y;
    while (true) {
        var again: u64 = 0;
        for (&r, x) |*to, y| {
            const next = 0.5 * (to.* + y / to.*);
            again |= @intFromBool(next < to.*);
            to.* = if (next < to.*) next else to.*; // one that is ready stays as it is
        }
        if (again == 0) return r;
    }
}

fn advance(b: *[35]f64, dt: f64) void {
    var d: [3][12]f64 = @splat(@splat(0));
    var dd: [12]f64 = @splat(1); // ten, and two that are only there to be twelve
    for (pairs, 0..) |p, k| {
        for (&d, 0..) |*c, at| c[k] = b[p[0] + at] - b[p[1] + at];
    }
    for (0..10) |k| dd[k] = d[0][k] * d[0][k] + d[1][k] * d[1][k] + d[2][k] * d[2][k];
    const r = roots(&dd);
    var mag: [12]f64 = undefined;
    for (&mag, dd, r) |*to, x, y| to.* = dt / (x * y);
    for (pairs, 0..) |p, k| {
        const mi = b[p[0] + 6] * mag[k];
        const mj = b[p[1] + 6] * mag[k];
        for (d, 0..) |c, at| {
            b[p[0] + 3 + at] -= c[k] * mj;
            b[p[1] + 3 + at] += c[k] * mi;
        }
    }
    var i: usize = 0;
    while (i < 35) : (i += 7) {
        b[i] += dt * b[i + 3];
        b[i + 1] += dt * b[i + 4];
        b[i + 2] += dt * b[i + 5];
    }
}

fn energy(b: *const [35]f64) f64 {
    var e: f64 = 0;
    var i: usize = 0;
    while (i < 35) : (i += 7) {
        const vx = b[i + 3];
        const vy = b[i + 4];
        const vz = b[i + 5];
        e += 0.5 * b[i + 6] * (vx * vx + vy * vy + vz * vz);
        var j = i + 7;
        while (j < 35) : (j += 7) {
            const dx = b[i] - b[j];
            const dy = b[i + 1] - b[j + 1];
            const dz = b[i + 2] - b[j + 2];
            e -= b[i + 6] * b[j + 6] / root(dx * dx + dy * dy + dz * dz);
        }
    }
    return e;
}

fn solve(n: u64) i64 {
    var b = [35]f64{
        0.0,                0.0,                 0.0,                  0.0,                 0.0,                0.0,                   39.47841760435743,
        4.841431442464721,  -1.1603200440274284, -0.10362204447112311, 0.606326392995832,   2.81198684491626,   -0.02521836165988763,  0.03769367487038949,
        8.34336671824458,   4.124798564124305,   -0.403523417114321,   -1.0107743461787924, 1.8256623712304119, 0.008415761376584154,  0.011286326131968767,
        12.894369562139131, -15.111151401698631, -0.22330757889265573, 1.0827910064415354,  0.8687130181696082, -0.010832637401363636, 0.0017237240570597112,
        15.379697114850917, -25.919314609987964, 0.17925877295037118,  0.979090732243898,   0.5946989986476761, -0.034755955504078104, 0.0020336868699246304,
    };
    for (0..n) |_| advance(&b, 0.01);
    return @intFromFloat(energy(&b) * 1e15);
}

pub fn main() !void {
    var buf: [64]u8 = undefined;
    const len = linux.read(0, &buf, buf.len);
    const n = try std.fmt.parseInt(u64, std.mem.trim(u8, buf[0..len], " \n"), 10);
    const text = try std.fmt.bufPrint(&buf, "{d}\n", .{solve(n)});
    _ = linux.write(1, text.ptr, text.len);
}
