fn lower_bound(a: &mut [u64], size: u64, x: u64) -> u64 {
    let mut low: u64 = 0;
    let mut high = size;
    while low < high {
        let middle = (low + high) / 2;
        if a[middle as usize] < x {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

fn solve(n: u64) -> u64 {
    let size: u64 = 1048576;
    let mut a = vec![0u64; size as usize];
    let mut i: u64 = 0;
    while i < size {
        a[i as usize] = i * 2048;
        i += 1;
    }
    let mut total: u64 = 0;
    let mut seed: u64 = 42;
    i = 0;
    while i < n {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        total += lower_bound(&mut a, size, seed);
        i += 1;
    }
    total
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
