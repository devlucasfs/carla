fn sift_down(a: &mut [u64], start: u64, size: u64) {
    let mut root = start;
    let x = a[root as usize];
    let mut child = root * 2 + 1;
    while child < size {
        if child + 1 < size && a[child as usize] < a[(child + 1) as usize] {
            child += 1;
        }
        if a[child as usize] <= x {
            break;
        }
        a[root as usize] = a[child as usize];
        root = child;
        child = root * 2 + 1;
    }
    a[root as usize] = x;
}

fn fill(a: &mut [u64], size: u64) {
    let mut seed: u64 = 42;
    let mut i: u64 = 0;
    while i < size {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        a[i as usize] = seed;
        i += 1;
    }
}

fn digest(a: &mut [u64], size: u64) -> u64 {
    let mut h: u64 = 0;
    let mut i: u64 = 0;
    while i < size {
        h = (h * 31 + a[i as usize]) % 1000000007;
        i += 1;
    }
    h
}

fn solve(n: u64) -> u64 {
    let mut a = vec![0u64; n as usize];
    fill(&mut a, n);
    let mut i = n / 2;
    while i > 0 {
        i -= 1;
        sift_down(&mut a, i, n);
    }
    let mut end = n;
    while end > 1 {
        end -= 1;
        let t = a[0];
        a[0] = a[end as usize];
        a[end as usize] = t;
        sift_down(&mut a, 0, end);
    }
    digest(&mut a, n)
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
