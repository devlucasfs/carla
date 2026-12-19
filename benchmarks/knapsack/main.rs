fn solve(n: u64) -> u64 {
    let mut best = vec![0u64; (n + 1) as usize];
    let mut seed: u64 = 42;
    let mut item: u64 = 0;
    while item < 200 {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        let weight = (seed >> 16) % 100 + 1;
        seed = (seed * 1103515245 + 12345) % 2147483648;
        let value = (seed >> 16) % 1000;
        let mut c = n;
        while c >= weight {
            let candidate = best[(c - weight) as usize] + value;
            if candidate > best[c as usize] {
                best[c as usize] = candidate;
            }
            c -= 1;
        }
        item += 1;
    }
    best[n as usize]
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
