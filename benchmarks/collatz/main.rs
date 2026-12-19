fn solve(n: u64) -> u64 {
    let mut best = 0;
    for i in 1..=n {
        let mut x = i;
        let mut steps = 0;
        while x != 1 {
            if x % 2 == 0 {
                x = x / 2;
            } else {
                x = x * 3 + 1;
            }
            steps += 1;
        }
        if steps > best {
            best = steps;
        }
    }
    best
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
