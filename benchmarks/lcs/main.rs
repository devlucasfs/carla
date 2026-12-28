fn solve(n: usize) -> u64 {
    let mut seed = 42;
    let (a, b): (Vec<u8>, Vec<u8>) = (0..n)
        .map(|_| ((next(&mut seed) >> 16 & 3) as u8, (next(&mut seed) >> 16 & 3) as u8))
        .unzip();
    let mut row = vec![0; n];
    for x in &a {
        let (mut diagonal, mut left) = (0, 0);
        for (cell, y) in row.iter_mut().zip(&b) {
            let above = *cell;
            left = if x == y { diagonal + 1 } else { above.max(left) };
            *cell = left;
            diagonal = above;
        }
    }
    row.last().copied().unwrap_or(0)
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
