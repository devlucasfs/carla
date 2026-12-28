fn quicksort(a: &mut [u64]) {
    if a.len() < 24 {
        for i in 1..a.len() {
            let x = a[i];
            let mut j = i;
            while j > 0 && a[j - 1] > x {
                a[j] = a[j - 1];
                j -= 1;
            }
            a[j] = x;
        }
        return;
    }
    a.swap(0, (a.len() - 1) / 2);
    let (pivot, rest) = a.split_first_mut().unwrap();
    let mut small = 0;
    for i in 0..rest.len() {
        let less = rest[i] < *pivot;
        rest.swap(i, small);
        small += less as usize;
    }
    a.swap(0, small);
    let (low, high) = a.split_at_mut(small);
    quicksort(low);
    quicksort(&mut high[1..]);
}

fn solve(n: usize) -> u64 {
    let mut seed = 42;
    let mut a: Vec<u64> = (0..n + 2).map(|_| next(&mut seed)).collect();
    a[0] = 0;
    quicksort(&mut a[1..=n]);
    digest(&a[..=n])
}

fn next(seed: &mut u64) -> u64 {
    *seed = (*seed * 1103515245 + 12345) % 2147483648;
    *seed
}

fn digest(a: &[u64]) -> u64 {
    a.iter().fold(0, |h, x| (h * 31 + x) % 1000000007)
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
