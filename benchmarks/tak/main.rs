fn takeuchi(x: u64, y: u64, z: u64) -> u64 {
    if y >= x {
        return z;
    }
    takeuchi(
        takeuchi(x - 1, y, z),
        takeuchi(y - 1, z, x),
        takeuchi(z - 1, x, y),
    )
}

fn solve(n: u64) -> u64 {
    takeuchi(n * 3 + 50, n * 2 + 50, n + 50)
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
