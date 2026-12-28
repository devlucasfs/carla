fn sum_of(a: &[u64]) -> u64 {
    a.iter().sum()
}

fn solve(n: u64) -> u64 {
    let mut a = vec![0; 2048];
    let mut total = 0;
    for round in 0..n {
        a[round as usize % 2048] = round;
        total += sum_of(&a) % 1000;
    }
    total
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
