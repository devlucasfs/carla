const LANES: usize = 4;
const BIG: f64 = 4503599627370496.0;

// Four divisors at a time. One that is after the root changes nothing: `x` would have a smaller one too
fn is_prime(x: u32) -> bool {
    let all = x as f64;
    let mut d: [f64; LANES] = [3.0, 5.0, 7.0, 9.0];
    if x < 11 { return x != 9; }
    while d[0] * d[0] <= all {
        let mut whole = 0;
        for d in &mut d {
            let near = (all / *d + BIG) - BIG;              // the nearest whole number
            whole += (near * *d == all) as u64;
            *d += 2.0 * LANES as f64;
        }
        if whole != 0 { return false; }
    }
    true
}

fn solve(n: u32) -> usize {
    1 + (3..=n).step_by(2).filter(|x| is_prime(*x)).count()
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
