const LANES: usize = 8;
const MODULUS: u64 = 1000003;

// Several powers at a time: none of them waits for the others
fn powers(base: [u64; LANES], exponent: u64) -> u64 {
    let mut result = [1; LANES];
    let mut b = base.map(|x| x % MODULUS);
    let mut e = exponent;
    while e > 0 {
        if e & 1 == 1 {
            for (r, b) in result.iter_mut().zip(&b) { *r = *r * b % MODULUS; }
        }
        b = b.map(|x| x * x % MODULUS);
        e >>= 1;
    }
    result.iter().sum()
}

fn solve(n: u64) -> u64 {
    // what is after `n` is 0, and so is its power
    (1..=n)
        .step_by(LANES)
        .map(|i| powers(std::array::from_fn(|k| if i + k as u64 <= n { i + k as u64 } else { 0 }), 1000001))
        .sum()
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
