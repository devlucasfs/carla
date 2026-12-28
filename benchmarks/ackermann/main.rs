// The tail calls are a loop, and one level of the recursion is inside each call
macro_rules! turn {
    ($m:ident, $x:ident, $inner:ident) => {
        loop {
            if $m == 0 { return $x + 1; }
            $x = if $x == 0 { 1 } else { $inner($m, $x - 1) };
            $m -= 1;
        }
    };
}

fn ackermann(mut m: u64, mut x: u64) -> u64 { turn!(m, x, inside) }

#[inline(always)]
fn inside(mut m: u64, mut x: u64) -> u64 { turn!(m, x, ackermann) }

fn solve(n: u64) -> u64 { ackermann(3, n) }

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
