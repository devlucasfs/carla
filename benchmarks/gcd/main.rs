fn gcd(first: u64, second: u64) -> u64 {
    let mut a = first;
    let mut b = second;
    while b != 0 {
        let rest = a % b;
        a = b;
        b = rest;
    }
    a
}

fn solve(n: u64) -> u64 {
    let mut total: u64 = 0;
    let mut i: u64 = 1;
    while i <= n {
        let mut j: u64 = 1;
        while j <= n {
            total += gcd(i, j);
            j += 1;
        }
        i += 1;
    }
    total
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
