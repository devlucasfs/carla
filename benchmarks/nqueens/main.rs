fn place(full: u64, cols: u64, left: u64, right: u64) -> u64 {
    if cols == full {
        return 1;
    }
    let mut count: u64 = 0;
    let mut free = full ^ (full & (cols | left | right));
    while free != 0 {
        let bit = free ^ (free & (free - 1));
        free = free ^ bit;
        count += place(
            full,
            cols | bit,
            ((left | bit) << 1) & full,
            (right | bit) >> 1,
        );
    }
    count
}

fn solve(n: u64) -> u64 {
    let full = (1u64 << n) - 1;
    place(full, 0, 0, 0)
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
