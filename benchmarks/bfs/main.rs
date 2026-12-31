fn next(seed: u64) -> u64 {
    (seed * 1103515245 + 12345) % 2147483648
}

fn solve(n: usize) -> u64 {
    let width = n + 2;
    let mut far = vec![0u32; width * width];
    let mut queue = vec![0u32; width * width];
    let mut seed = 42;
    for row in far.chunks_mut(width).skip(1).take(n) {
        for cell in &mut row[1..=n] {
            seed = next(seed);
            *cell = if (seed >> 16) % 5 == 0 { 0 } else { 1 };
        }
    }
    let start = width + 1;
    far[start] = 2;
    queue[0] = start as u32;
    let (mut head, mut tail) = (0, 1);
    let mut total = 0;
    while head < tail {
        let at = queue[head] as usize;
        head += 1;
        let away = far[at];
        total += away as u64 - 2;
        for to in [at - width, at - 1, at + 1, at + width] {
            if far[to] == 1 {
                far[to] = away + 1;
                queue[tail] = to as u32;
                tail += 1;
            }
        }
    }
    total * 10 + tail as u64 % 10
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
