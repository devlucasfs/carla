const LANES: usize = 4;

// Several points of a row at a time: one that left keeps its count
fn escape(cx: [f64; LANES], cy: f64) -> u64 {
    let (mut x, mut y) = ([0.0; LANES], [0.0; LANES]);
    let (mut inside, mut count) = ([1; LANES], [0; LANES]);
    for _ in 0..200 {
        for k in 0..LANES {
            let (xx, yy) = (x[k] * x[k], y[k] * y[k]);
            inside[k] = if xx + yy > 4.0 { 0 } else { inside[k] };
            count[k] += inside[k];
            y[k] = 2.0 * x[k] * y[k] + cy;
            x[k] = xx - yy + cx[k];
        }
        if inside == [0; LANES] { break; }
    }
    count.iter().sum()
}

fn alone(cx: f64, cy: f64) -> u64 {
    let (mut x, mut y) = (0.0, 0.0);
    for count in 0..200 {
        let (xx, yy) = (x * x, y * y);
        if xx + yy > 4.0 { return count; }
        y = 2.0 * x * y + cy;
        x = xx - yy + cx;
    }
    200
}

fn solve(n: u64) -> u64 {
    let size = n as f64;
    let at = |col: u64| col as f64 * 3.0 / size - 2.0;
    let whole = n - n % LANES as u64;
    (0..n)
        .map(|row| {
            let cy = row as f64 * 2.0 / size - 1.0;
            let most: u64 = (0..whole).step_by(LANES).map(|col| escape(std::array::from_fn(|k| at(col + k as u64)), cy)).sum();
            most + (whole..n).map(|col| alone(at(col), cy)).sum::<u64>()
        })
        .sum()
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
