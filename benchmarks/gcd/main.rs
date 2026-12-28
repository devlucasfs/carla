const LANES: usize = 16;

// 16 pairs at a time: one that is ready stays as it is
fn gcds(i: u64, j: u64) -> u64 {
    let mut a = [i as f32; LANES];
    let mut b: [f32; LANES] = std::array::from_fn(|k| (j + k as u64) as f32);
    while b.iter().any(|x| *x != 0.0) {
        for (a, b) in a.iter_mut().zip(&mut b) {
            let by = if *b != 0.0 { *b } else { 1.0 };
            let near = (*a / by + 8388608.0) - 8388608.0;         // the nearest whole number
            let over = *a - near * by;
            let rest = if over < 0.0 { over + by } else { over };
            *a = if *b != 0.0 { *b } else { *a };
            *b = if *b != 0.0 { rest } else { 0.0 };
        }
    }
    a.iter().map(|x| *x as u64).sum()
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 { (a, b) = (b, a % b); }
    a
}

fn solve(n: u64) -> u64 {
    assert!(n < 1 << 22);
    let whole = n - n % LANES as u64;
    (1..=n)
        .map(|i| (1..=whole).step_by(LANES).map(|j| gcds(i, j)).sum::<u64>() + (whole + 1..=n).map(|j| gcd(i, j)).sum::<u64>())
        .sum()
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
