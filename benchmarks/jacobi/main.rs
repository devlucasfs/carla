fn solve(n: usize) -> i64 {
    let mut a = vec![0.0; n * n];
    a[..n].fill(100.0);
    let mut b = a.clone();
    for _ in 0..100 {
        for (rows, to) in a.windows(3 * n).step_by(n).zip(b.chunks_exact_mut(n).skip(1)) {
            let (above, rest) = rows.split_at(n);
            let (row, below) = rest.split_at(n);
            for ((((to, above), below), left), right) in
                to[1..n - 1].iter_mut().zip(&above[1..]).zip(&below[1..]).zip(row).zip(&row[2..])
            {
                *to = 0.25 * (above + below + left + right);
            }
        }
        std::mem::swap(&mut a, &mut b);
    }
    let mut total = 0.0;
    for x in &a {
        total += x;
    }
    (total * 1e6) as i64
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
