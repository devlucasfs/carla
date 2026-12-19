fn solve(n: u64) -> u64 {
    let mut dist = vec![0u64; (n * n) as usize];
    let mut seed: u64 = 42;
    let mut i: u64 = 0;
    while i < n * n {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        dist[i as usize] = (seed >> 16) % 10000 + 1;
        i += 1;
    }
    let mut k: u64 = 0;
    while k < n {
        i = 0;
        while i < n {
            let first = dist[(i * n + k) as usize];
            let mut j: u64 = 0;
            while j < n {
                let through = first + dist[(k * n + j) as usize];
                if through < dist[(i * n + j) as usize] {
                    dist[(i * n + j) as usize] = through;
                }
                j += 1;
            }
            i += 1;
        }
        k += 1;
    }
    let mut total: u64 = 0;
    i = 0;
    while i < n * n {
        total += dist[i as usize];
        i += 1;
    }
    total
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
