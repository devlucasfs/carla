fn solve(n: u64) -> u64 {
    let mut composite = vec![0u8; n as usize + 1];
    let mut count = 0;
    let mut i = 2;
    while i <= n {
        if composite[i as usize] == 0 {
            count += 1;
            let mut j = i * i;
            while j <= n {
                composite[j as usize] = 1;
                j += i;
            }
        }
        i += 1;
    }
    count
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
