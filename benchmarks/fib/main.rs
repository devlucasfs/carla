fn solve(n: u64) -> u64 {
    if n < 2 {
        return n;
    }
    solve(n - 1) + solve(n - 2)
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
