// A place without free columns has no call, and one level of the recursion is inside each call
macro_rules! place {
    ($free:ident, $cols:ident, $left:ident, $right:ident, $full:ident, $inner:ident) => {{
        let (mut count, mut free) = (0, $free);
        while free != 0 {
            let bit = free & free.wrapping_neg();
            free &= free - 1;
            let (c, l, r) = ($cols | bit, ($left | bit) << 1, ($right | bit) >> 1);
            let next = $full & !(c | l | r);
            if next != 0 { count += $inner(next, c, l, r, $full); } else { if c == $full { count += 1; } }
        }
        count
    }};
}

fn place(free: u64, cols: u64, left: u64, right: u64, full: u64) -> u64 { place!(free, cols, left, right, full, inside) }

#[inline(always)]
fn inside(free: u64, cols: u64, left: u64, right: u64, full: u64) -> u64 { place!(free, cols, left, right, full, place) }

fn solve(n: u64) -> u64 {
    let full = (1 << n) - 1;
    place(full, 0, 0, 0, full)
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
