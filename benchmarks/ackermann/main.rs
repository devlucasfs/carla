fn ackermann(m: u64, x: u64) -> u64 {
    if m == 0 {
        return x + 1;
    }
    if x == 0 {
        return ackermann(m - 1, 1);
    }
    ackermann(m - 1, ackermann(m, x - 1))
}

fn solve(n: u64) -> u64 {
    ackermann(3, n)
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
