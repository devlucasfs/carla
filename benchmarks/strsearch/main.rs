use std::convert::TryInto;

const LENGTH: usize = 12;

fn count_matches(text: &[u8], pattern: &[u8; LENGTH]) -> usize {
    text.windows(LENGTH).filter(|part| part == pattern).count()
}

fn solve(n: usize) -> usize {
    let mut seed = 42;
    let text: Vec<u8> = (0..1048576).map(|_| ((next(&mut seed) >> 16) & 1) as u8 + 97).collect();
    (0..n)
        .map(|round| count_matches(&text, text[round * 1000..][..LENGTH].try_into().unwrap()))
        .sum()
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
