fn next(seed: u64) -> u64 {
    (seed * 1103515245 + 12345) % 2147483648
}

fn solve(n: usize) -> u64 {
    let mut seed = 42;
    let mut a = vec![0; n];
    let mut b = vec![0; n];
    for x in &mut a {
        seed = next(seed);
        *x = seed;
    }
    for shift in [0, 8, 16, 24] {
        let mut places = [0usize; 256];
        for x in &a {
            places[(x >> shift & 255) as usize] += 1;
        }
        let mut sum = 0;
        for place in &mut places {
            let many = *place;
            *place = sum;
            sum += many;
        }
        for &x in &a {
            let place = &mut places[(x >> shift & 255) as usize];
            b[*place] = x;
            *place += 1;
        }
        std::mem::swap(&mut a, &mut b);
    }
    a.iter().fold(0, |h, x| (h * 31 + x) % 1000000007)
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
