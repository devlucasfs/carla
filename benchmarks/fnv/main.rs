fn hash_bytes(data: &mut [u8], size: u64, seed: u64) -> u64 {
    let mut h = seed;
    let mut i: u64 = 0;
    while i < size {
        h = (h ^ (data[i as usize] as u64)).wrapping_mul(1099511628211);
        i += 1;
    }
    h
}

fn solve(n: u64) -> u64 {
    let size: u64 = 1048576;
    let mut data = vec![0u8; size as usize];
    let mut seed: u64 = 42;
    let mut i: u64 = 0;
    while i < size {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        data[i as usize] = ((seed >> 16) & 255) as u8;
        i += 1;
    }
    let mut h: u64 = 1469598103934665603;
    let mut rounds: u64 = 0;
    while rounds < n {
        h = hash_bytes(&mut data, size, h);
        rounds += 1;
    }
    h >> 1
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
