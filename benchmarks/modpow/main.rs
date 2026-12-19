fn power(base: u64, exponent: u64, modulus: u64) -> u64 {
    let mut result: u64 = 1;
    let mut b = base % modulus;
    let mut e = exponent;
    while e > 0 {
        if (e & 1) == 1 {
            result = (result * b) % modulus;
        }
        b = (b * b) % modulus;
        e = e >> 1;
    }
    result
}

fn solve(n: u64) -> u64 {
    let mut total: u64 = 0;
    let mut i: u64 = 1;
    while i <= n {
        total += power(i, 1000001, 1000003);
        i += 1;
    }
    total
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
