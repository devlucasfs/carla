fn solve(n: u64) -> u64 {
    let n = n as usize;
    let mut a = vec![0u64; n * n];
    let mut b = vec![0u64; n * n];
    for i in 0..n * n {
        a[i] = i as u64 % 7 + 1;
        b[i] = i as u64 % 5 + 1;
    }

    let mut total = 0;
    for row in 0..n {
        for col in 0..n {
            let mut sum = 0;
            for k in 0..n {
                sum += a[row * n + k] * b[k * n + col];
            }
            total += sum ^ col as u64;
        }
    }
    total
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
