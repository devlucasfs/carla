fn is_prime(x: u64) -> u64 {
    let mut d: u64 = 3;
    while d * d <= x {
        if x % d == 0 {
            return 0;
        }
        d += 2;
    }
    1
}

fn solve(n: u64) -> u64 {
    let mut count: u64 = 1;
    let mut i: u64 = 3;
    while i <= n {
        count += is_prime(i);
        i += 2;
    }
    count
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
