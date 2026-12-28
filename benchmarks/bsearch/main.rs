const LANES: usize = 16;

// 16 searches at a time: while one waits for the memory, the others go on
fn places(a: &[u64], x: [u64; LANES]) -> [usize; LANES] {
    let mut low = [0; LANES];
    let mut left = a.len();
    while left > 1 {
        let half = left / 2;
        for (low, x) in low.iter_mut().zip(&x) { *low += if a[*low + half - 1] < *x { half } else { 0 }; }
        left -= half;
    }
    for (low, x) in low.iter_mut().zip(&x) { *low += (a[*low] < *x) as usize; }
    low
}

fn solve(n: usize) -> usize {
    let a: Vec<u64> = (0..1048576).map(|i| i * 2048).collect();
    let mut seed = 42;
    let mut total = 0;
    for first in (0..n).step_by(LANES) {
        let many = LANES.min(n - first);
        let mut x = [0; LANES];
        x[..many].fill_with(|| next(&mut seed));
        total += places(&a, x)[..many].iter().sum::<usize>();
    }
    total
}

fn next(seed: &mut u64) -> u64 {
    *seed = (*seed * 1103515245 + 12345) % 2147483648;
    *seed
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
