fn solve(n: u64) -> u64 {
    let mut a = vec![0u8; (n + 1) as usize];
    let mut b = vec![0u8; (n + 1) as usize];
    let mut seed: u64 = 42;
    let mut i: u64 = 0;
    while i < n {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        a[i as usize] = ((seed >> 16) & 3) as u8;
        seed = (seed * 1103515245 + 12345) % 2147483648;
        b[i as usize] = ((seed >> 16) & 3) as u8;
        i += 1;
    }
    let mut row = vec![0u64; (n + 1) as usize];
    i = 0;
    while i < n {
        let mut diagonal: u64 = 0;
        let mut j: u64 = 0;
        while j < n {
            let above = row[(j + 1) as usize];
            if (a[i as usize] as u64) == (b[j as usize] as u64) {
                row[(j + 1) as usize] = diagonal + 1;
            } else {
                if row[j as usize] > above {
                    row[(j + 1) as usize] = row[j as usize];
                }
            }
            diagonal = above;
            j += 1;
        }
        i += 1;
    }
    row[n as usize]
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
