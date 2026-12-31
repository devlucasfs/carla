fn next(seed: u64) -> u64 {
    (seed * 1103515245 + 12345) % 2147483648
}

fn solve(n: usize) -> i64 {
    let mut seed = 42;
    let mut a = vec![0.0; n * n];
    for x in &mut a {
        seed = next(seed);
        *x = ((seed >> 16) % 1000) as f64 / 1000.0;
    }
    for x in a.iter_mut().step_by(n + 1) {
        *x += n as f64;
    }
    for k in 0..n {
        let (done, rest) = a.split_at_mut((k + 1) * n);
        let top = &done[k * n + k..];
        for row in rest.chunks_exact_mut(n) {
            let row = &mut row[k..];
            let times = row[0] / top[0];
            row[0] = times;
            for (x, t) in row[1..].iter_mut().zip(&top[1..]) {
                *x -= times * t;
            }
        }
    }
    let mut total = 0.0;
    for x in a.iter().step_by(n + 1) {
        total += x;
    }
    (total * 1e6) as i64
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
