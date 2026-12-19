fn count_matches(text: &mut [u8], size: u64, pattern: &mut [u8], length: u64) -> u64 {
    let mut count: u64 = 0;
    let mut i: u64 = 0;
    while i + length <= size {
        let mut j: u64 = 0;
        while j < length && (text[(i + j) as usize] as u64) == (pattern[j as usize] as u64) {
            j += 1;
        }
        if j == length {
            count += 1;
        }
        i += 1;
    }
    count
}

fn solve(n: u64) -> u64 {
    let size: u64 = 1048576;
    let mut text = vec![0u8; size as usize];
    let mut seed: u64 = 42;
    let mut i: u64 = 0;
    while i < size {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        text[i as usize] = (((seed >> 16) & 1) + 97) as u8;
        i += 1;
    }
    let length: u64 = 12;
    let mut pattern = vec![0u8; length as usize];
    let mut total: u64 = 0;
    let mut rounds: u64 = 0;
    while rounds < n {
        i = 0;
        while i < length {
            pattern[i as usize] = (text[(rounds * 1000 + i) as usize] as u64) as u8;
            i += 1;
        }
        total += count_matches(&mut text, size, &mut pattern, length);
        rounds += 1;
    }
    total
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
