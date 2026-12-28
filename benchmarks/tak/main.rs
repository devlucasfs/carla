// The last call is a loop, and a call that would only answer isn't made
#[inline(always)]
fn ask(x: u64, y: u64, z: u64) -> u64 {
    if y >= x { z } else { takeuchi(x, y, z) }
}

fn takeuchi(mut x: u64, mut y: u64, mut z: u64) -> u64 {
    while y < x {
        (x, y, z) = (ask(x - 1, y, z), ask(y - 1, z, x), ask(z - 1, x, y));
    }
    z
}

fn solve(n: u64) -> u64 { takeuchi(n * 3 + 50, n * 2 + 50, n + 50) }

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
