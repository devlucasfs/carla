fn solve(n: usize) -> u64 {
    let a: Vec<u64> = (0..n * n).map(|i| i as u64 % 7 + 1).collect();
    let b: Vec<u64> = (0..n * n).map(|i| i as u64 % 5 + 1).collect();
    let mut sums = vec![0; n];
    let mut total = 0;
    for row in a.chunks_exact(n) {
        sums.fill(0);
        for (x, other) in row.iter().zip(b.chunks_exact(n)) {
            for (sum, y) in sums.iter_mut().zip(other) {
                *sum += x * y;
            }
        }
        total += sums.iter().zip(0..).map(|(sum, col)| sum ^ col).sum::<u64>();
    }
    total
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
