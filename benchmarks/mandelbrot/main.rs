fn escape(cx: f64, cy: f64) -> u64 {
    let mut x = 0.0;
    let mut y = 0.0;
    for count in 0..200 {
        let xx = x * x;
        let yy = y * y;
        if xx + yy > 4.0 {
            return count;
        }
        y = 2.0 * x * y + cy;
        x = xx - yy + cx;
    }
    200
}

fn solve(n: u64) -> u64 {
    let size = n as f64;
    let mut total = 0;
    for row in 0..n {
        let cy = row as f64 * 2.0 / size - 1.0;
        for col in 0..n {
            total += escape(col as f64 * 3.0 / size - 2.0, cy);
        }
    }
    total
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
