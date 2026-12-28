const LANES: usize = 4;

// The odd number after x, and how many steps away: x * 3 + 1, and all of its halves at once
#[inline(always)]
fn step(x: &mut u64, steps: &mut u64) {
    let y = *x * 3 + 1;
    let zeros = y.trailing_zeros();
    *x = y >> zeros;
    *steps += zeros as u64 + 1;
}

#[inline(always)]
fn first(i: u64) -> (u64, u64) {
    (i >> i.trailing_zeros(), i.trailing_zeros() as u64)
}

// Four numbers at a time: one that gets to 1 gives its place to the next number
fn solve(n: u64) -> u64 {
    let (mut best, mut i) = (0, LANES as u64 + 1);
    if n < LANES as u64 { return (1..=n).map(alone).max().unwrap_or(0); }
    let mut lanes: [(u64, u64); LANES] = std::array::from_fn(|k| first(k as u64 + 1));
    'all: loop {
        for (x, steps) in &mut lanes {
            while *x == 1 {
                best = best.max(*steps);
                if i > n { break 'all; }
                (*x, *steps) = first(i);
                i += 1;
            }
            step(x, steps);
        }
    }
    for (mut x, mut steps) in lanes {
        while x != 1 { step(&mut x, &mut steps); }
        best = best.max(steps);
    }
    best
}

fn alone(i: u64) -> u64 {
    let (mut x, mut steps) = first(i);
    while x != 1 { step(&mut x, &mut steps); }
    steps
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
