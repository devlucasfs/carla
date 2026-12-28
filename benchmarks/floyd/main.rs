fn solve(n: usize) -> u64 {
    let mut seed = 42;
    let mut dist: Vec<u64> = (0..n * n).map(|_| (next(&mut seed) >> 16) % 10000 + 1).collect();
    for k in 0..n {
        let through = dist[k * n..][..n].to_vec();
        for row in dist.chunks_exact_mut(n) {
            let first = row[k];
            for (to, second) in row.iter_mut().zip(&through) {
                *to = (*to).min(first + second);
            }
        }
    }
    dist.iter().sum()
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
