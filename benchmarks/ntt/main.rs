fn next(seed: u64) -> u64 {
    (seed * 1103515245 + 12345) % 2147483648
}

const PRIME: u64 = 998244353;

fn power(mut b: u64, mut e: u64) -> u64 {
    let mut result = 1;
    while e > 0 {
        if e & 1 == 1 {
            result = result * b % PRIME;
        }
        b = b * b % PRIME;
        e >>= 1;
    }
    result
}

fn transform(a: &mut [u64], roots: &mut [u64], root: u64) {
    let size = a.len();
    let mut j = 0;
    for i in 1..size {
        let mut bit = size >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            a.swap(i, j);
        }
    }
    let mut width = 1;
    while width < size {
        let step = power(root, (size / (width * 2)) as u64);
        roots[0] = 1;
        for i in 1..width {
            roots[i] = roots[i - 1] * step % PRIME;
        }
        for part in a.chunks_exact_mut(width * 2) {
            let (low, high) = part.split_at_mut(width);
            for ((l, h), r) in low.iter_mut().zip(high).zip(roots.iter()) {
                let x = *l;
                let y = *h * r % PRIME;
                *l = if x + y >= PRIME { x + y - PRIME } else { x + y };
                *h = if x >= y { x - y } else { x + PRIME - y };
            }
        }
        width *= 2;
    }
}

fn solve(n: u64) -> u64 {
    let size = 1usize << n;
    let mut a = vec![0; size];
    let mut roots = vec![0; size];
    let mut seed = 42;
    for x in &mut a[..size / 2] {
        seed = next(seed);
        *x = seed % PRIME;
    }
    let root = power(3, (PRIME - 1) / size as u64);
    transform(&mut a, &mut roots, root);
    for x in &mut a {
        *x = *x * *x % PRIME;
    }
    transform(&mut a, &mut roots, power(root, PRIME - 2));
    a.iter().fold(0, |h, x| (h * 31 + x) % 1000000007)
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
