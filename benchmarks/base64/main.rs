fn next(seed: u64) -> u64 {
    (seed * 1103515245 + 12345) % 2147483648
}

fn encode(from: &[u8], to: &mut [u8], letters: &[u8; 64]) {
    for (three, four) in from.chunks_exact(3).zip(to.chunks_exact_mut(4)) {
        let bits = (three[0] as usize) << 16 | (three[1] as usize) << 8 | three[2] as usize;
        four[0] = letters[bits >> 18];
        four[1] = letters[bits >> 12 & 63];
        four[2] = letters[bits >> 6 & 63];
        four[3] = letters[bits & 63];
    }
}

fn solve(n: usize) -> u64 {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut from = vec![0; 786432];
    let mut to = vec![0; from.len() / 3 * 4];
    let mut seed = 42;
    for x in &mut from {
        seed = next(seed);
        *x = (seed >> 16) as u8;
    }
    let mut h = 0;
    for turn in 0..n {
        from[turn] = turn as u8;
        encode(&from, &mut to, letters);
        h = (h * 31 + to[turn * 7] as u64) % 1000000007;
    }
    to.iter().fold(h, |h, &x| (h * 31 + x as u64) % 1000000007)
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
