const LANES: usize = 4;

fn cell(i: u64, j: u64) -> f64 {
    1.0 / ((i + j) * (i + j + 1) / 2 + i + 1) as f64
}

// Four sums at a time, each one in its order
fn times(v: &[f64], out: &mut [f64], cell: impl Fn(u64, u64) -> f64) {
    for (part, to) in out.chunks_mut(LANES).enumerate() {
        let first = (part * LANES) as u64;
        let mut sums = [0.0; LANES];
        for (j, x) in (0..).zip(v) {
            for (k, sum) in (0..).zip(&mut sums) { *sum += cell(first + k, j) * x; }
        }
        to.copy_from_slice(&sums[..to.len()]);
    }
}

fn solve(n: usize) -> i64 {
    let mut u = vec![1.0; n];
    let mut v = vec![0.0; n];
    let mut t = vec![0.0; n];
    for _ in 0..10 {
        times(&u, &mut t, cell);
        times(&t, &mut v, |i, j| cell(j, i));
        times(&v, &mut t, cell);
        times(&t, &mut u, |i, j| cell(j, i));
    }
    let uv: f64 = u.iter().zip(&v).map(|(x, y)| x * y).sum();
    let vv: f64 = v.iter().map(|y| y * y).sum();
    (uv / vv * 1e15) as i64
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
