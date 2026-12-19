fn solve(n: u64) -> u64 {
    let size: u64 = 1048576;
    let mut following = vec![0u64; size as usize];
    let mut i: u64 = 0;
    while i < size {
        following[i as usize] = i;
        i += 1;
    }
    let mut seed: u64 = 42;
    i = size - 1;
    while i > 0 {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        let j = seed % i;
        let t = following[i as usize];
        following[i as usize] = following[j as usize];
        following[j as usize] = t;
        i -= 1;
    }
    let mut at: u64 = 0;
    let mut total: u64 = 0;
    let mut steps: u64 = 0;
    while steps < n {
        at = following[at as usize];
        total += at;
        steps += 1;
    }
    total
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
