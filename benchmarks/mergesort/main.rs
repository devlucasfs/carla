fn next(seed: u64) -> u64 {
    (seed * 1103515245 + 12345) % 2147483648
}

fn merge(left: &[u64], right: &[u64], to: &mut [u64]) {
    let (mut i, mut j, mut k) = (0, 0, 0);
    while i < left.len() && j < right.len() {
        let (a, b) = (left[i], right[j]);
        to[k] = if b < a { b } else { a };
        j += (b < a) as usize;
        i += (b >= a) as usize;
        k += 1;
    }
    let rest = k + left.len() - i;
    to[k..rest].copy_from_slice(&left[i..]);
    to[rest..].copy_from_slice(&right[j..]);
}

fn solve(n: usize) -> u64 {
    let mut seed = 42;
    let mut a = vec![0; n];
    let mut b = vec![0; n];
    for x in &mut a {
        seed = next(seed);
        *x = seed;
    }
    let mut width = 1;
    while width < n {
        for (from, to) in a.chunks(width * 2).zip(b.chunks_mut(width * 2)) {
            let (left, right) = from.split_at(width.min(from.len()));
            merge(left, right, to);
        }
        std::mem::swap(&mut a, &mut b);
        width *= 2;
    }
    a.iter().fold(0, |h, x| (h * 31 + x) % 1000000007)
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
