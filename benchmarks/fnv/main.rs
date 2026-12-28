fn hash_bytes(data: &[u8], seed: u64) -> u64 {
    data.iter().fold(seed, |h, x| (h ^ *x as u64).wrapping_mul(1099511628211))
}

fn solve(n: u64) -> u64 {
    let mut seed = 42;
    let data: Vec<u8> = (0..1048576).map(|_| (next(&mut seed) >> 16) as u8).collect();
    (0..n).fold(1469598103934665603, |h, _| hash_bytes(&data, h)) >> 1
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
