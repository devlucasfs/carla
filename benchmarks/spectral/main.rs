fn cell(i: u64, j: u64) -> f64 {
    1.0 / ((i + j) * (i + j + 1) / 2 + i + 1) as f64
}

fn times(v: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        let mut sum = 0.0;
        for j in 0..v.len() {
            sum += cell(i as u64, j as u64) * v[j];
        }
        out[i] = sum;
    }
}

fn times_transposed(v: &[f64], out: &mut [f64]) {
    for i in 0..out.len() {
        let mut sum = 0.0;
        for j in 0..v.len() {
            sum += cell(j as u64, i as u64) * v[j];
        }
        out[i] = sum;
    }
}

fn solve(n: u64) -> i64 {
    let mut u = vec![1.0; n as usize];
    let mut v = vec![0.0; n as usize];
    let mut t = vec![0.0; n as usize];

    for _ in 0..10 {
        times(&u, &mut t);
        times_transposed(&t, &mut v);
        times(&v, &mut t);
        times_transposed(&t, &mut u);
    }

    let mut uv = 0.0;
    let mut vv = 0.0;
    for i in 0..u.len() {
        uv += u[i] * v[i];
        vv += v[i] * v[i];
    }
    (uv / vv * 1e15) as i64
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
