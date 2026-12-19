fn sum_of(a: &mut [u64], size: u64) -> u64 {
    let mut total: u64 = 0;
    let mut i: u64 = 0;
    while i < size {
        total += a[i as usize];
        i += 1;
    }
    total
}

fn solve(n: u64) -> u64 {
    let size: u64 = 2048;
    let mut a = vec![0u64; size as usize];
    let mut total: u64 = 0;
    let mut rounds: u64 = 0;
    while rounds < n {
        a[(rounds % size) as usize] = rounds;
        total += sum_of(&mut a, size) % 1000;
        rounds += 1;
    }
    total
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
