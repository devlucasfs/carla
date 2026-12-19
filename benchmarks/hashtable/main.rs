fn slot_of(keys: &mut [u64], mask: u64, key: u64) -> u64 {
    let mut at = ((key * 2654435769) >> 15) & mask;
    while keys[at as usize] != 0 && keys[at as usize] != key {
        at = (at + 1) & mask;
    }
    at
}

fn solve(n: u64) -> u64 {
    let size: u64 = 1048576;
    let mut keys = vec![0u64; size as usize];
    let mut counts = vec![0u64; size as usize];
    let mut seed: u64 = 42;
    let mut i: u64 = 0;
    while i < n {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        let key = (seed >> 8) % 500000 + 1;
        let at = slot_of(&mut keys, size - 1, key);
        keys[at as usize] = key;
        counts[at as usize] = counts[at as usize] + 1;
        i += 1;
    }
    let mut total: u64 = 0;
    i = 0;
    while i < size {
        total += counts[i as usize] * counts[i as usize];
        i += 1;
    }
    total
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
