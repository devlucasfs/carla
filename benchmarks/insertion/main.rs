fn insertion_sort(a: &mut [u64], size: u64) {
    let mut i: u64 = 1;
    while i < size {
        let x = a[i as usize];
        let mut j = i;
        while j > 0 && a[(j - 1) as usize] > x {
            a[j as usize] = a[(j - 1) as usize];
            j -= 1;
        }
        a[j as usize] = x;
        i += 1;
    }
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
    insertion_sort(&mut a, n);
    digest(&mut a, n)
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
