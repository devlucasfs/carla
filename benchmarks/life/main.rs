// First the three rows together, and then three of those: less sums for each place
#[inline(always)]
fn step(now: &[u8], after: &mut [u8], side: usize) {
    let mut three = [0u8; 512];
    let three = &mut three[..side];
    for y in 1..side - 1 {
        let up = &now[(y - 1) * side..][..side];
        let mid = &now[y * side..][..side];
        let down = &now[(y + 1) * side..][..side];
        for x in 0..side { three[x] = up[x] + mid[x] + down[x]; }

        let inside = side - 2;
        let (left, here, right) = (&three[..inside], &three[1..][..inside], &three[2..][..inside]);
        let (own, out) = (&mid[1..][..inside], &mut after[y * side + 1..][..inside]);
        for x in 0..inside {
            let all = left[x] + here[x] + right[x];         // with its own
            out[x] = ((all == 3) | ((all == 4) & (own[x] == 1))) as u8;
        }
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
        step(&a, &mut b, side as usize);
        step(&b, &mut a, side as usize);
        generation += 1;
    }
    let mut alive: u64 = 0;
    i = 0;
    while i < side * side {
        alive += a[i as usize] as u64;
        i += 1;
    }
    alive
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
