fn step(now: &mut [u8], after: &mut [u8], side: u64) {
    let mut y: u64 = 1;
    while y < side - 1 {
        let mut x: u64 = 1;
        while x < side - 1 {
            let at = y * side + x;
            let around = (now[(at - side - 1) as usize] as u64)
                + (now[(at - side) as usize] as u64)
                + (now[(at - side + 1) as usize] as u64)
                + (now[(at - 1) as usize] as u64)
                + (now[(at + 1) as usize] as u64)
                + (now[(at + side - 1) as usize] as u64)
                + (now[(at + side) as usize] as u64)
                + (now[(at + side + 1) as usize] as u64);
            if around == 3 || (around == 2 && (now[at as usize] as u64) == 1) {
                after[at as usize] = 1;
            } else {
                after[at as usize] = 0;
            }
            x += 1;
        }
        y += 1;
    }
}

fn solve(n: u64) -> u64 {
    let side: u64 = 512;
    let mut a = vec![0u8; (side * side) as usize];
    let mut b = vec![0u8; (side * side) as usize];
    let mut seed: u64 = 42;
    let mut i: u64 = 0;
    while i < side * side {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        a[i as usize] = ((seed >> 16) & 1) as u8;
        i += 1;
    }
    let mut generation: u64 = 0;
    while generation < n {
        step(&mut a, &mut b, side);
        step(&mut b, &mut a, side);
        generation += 1;
    }
    let mut alive: u64 = 0;
    i = 0;
    while i < side * side {
        alive += (a[i as usize] as u64);
        i += 1;
    }
    alive
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
