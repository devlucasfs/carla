fn sift_down(a: &mut [u64], start: usize) {
    let mut root = start;
    let x = a[root];
    let mut child = root * 2 + 1;
    while child < a.len() {
        if child + 1 < a.len() && a[child] < a[child + 1] {
            child += 1;
        }
        if a[child] <= x {
            break;
        }
        a[root] = a[child];
        root = child;
        child = root * 2 + 1;
    }
    a[root] = x;
}

fn solve(n: u64) -> u64 {
    let mut seed = 42;
    let mut a: Vec<u64> = (0..n).map(|_| next(&mut seed)).collect();
    for i in (0..a.len() / 2).rev() {
        sift_down(&mut a, i);
    }
    for end in (1..a.len()).rev() {
        a.swap(0, end);
        sift_down(&mut a[..end], 0);
    }
    digest(&a)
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
