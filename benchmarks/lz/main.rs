fn next(seed: u64) -> u64 {
    (seed * 1103515245 + 12345) % 2147483648
}

fn squeeze(text: &[u8], last: &mut [u32; 65536]) -> u64 {
    let mut h = 0;
    let mut i = 0;
    while i + 4 <= text.len() {
        let four = u32::from_le_bytes([text[i], text[i + 1], text[i + 2], text[i + 3]]) as u64;
        let slot = (four * 2654435761 >> 16 & 65535) as usize;
        let before = last[slot] as usize;
        last[slot] = i as u32 + 1;
        let length = if before > 0 {
            text[before - 1..].iter().zip(&text[i..]).take_while(|(x, y)| x == y).count()
        } else {
            0
        };
        if length >= 4 {
            h = (h * 31 + (length * 65536 + i - before) as u64) % 1000000007;
            i += length;
        } else {
            h = (h * 31 + text[i] as u64) % 1000000007;
            i += 1;
        }
    }
    h
}

fn solve(n: usize) -> u64 {
    let size = 1048576;
    let mut text = Vec::with_capacity(size + 9);
    let mut seed = 42;
    while text.len() < size {
        seed = next(seed);
        let word = seed >> 16 & 255;
        text.extend((0..3 + word % 6).map(|k| (97 + (word * 7 + k * k * 5) % 26) as u8));
        text.push(32);
    }
    text.truncate(size);
    let mut last = [0; 65536];
    let mut total = 0;
    for turn in 0..n {
        text[turn * 100] = 33;
        last.fill(0);
        total += squeeze(&text, &mut last);
    }
    total
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
