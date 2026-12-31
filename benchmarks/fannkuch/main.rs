fn flips_of(p: &mut [u64]) -> u64 {
    let mut flips = 0;
    while p[0] != 0 {
        let last = p[0] as usize;
        p[..=last].reverse();
        flips += 1;
    }
    flips
}

fn solve(n: usize) -> u64 {
    let mut now: Vec<u64> = (0..n as u64).collect();
    let mut turned = vec![0; n];
    let mut count = vec![0; n];
    let (mut total, mut most) = (0, 0);
    let mut r = n;
    loop {
        while r > 1 {
            count[r - 1] = r;
            r -= 1;
        }
        turned.copy_from_slice(&now);
        let flips = flips_of(&mut turned);
        total += flips;
        most = most.max(flips);
        loop {
            if r == n {
                return total * 1000 + most;
            }
            now[..=r].rotate_left(1);
            count[r] -= 1;
            if count[r] > 0 {
                break;
            }
            r += 1;
        }
    }
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
