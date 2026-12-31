fn solve(n: u64) -> u64 {
    let mut digits = vec![1];
    for x in 2..=n {
        let mut carry = 0;
        for digit in &mut digits {
            let value = *digit * x + carry;
            carry = value / 1000000000;
            *digit = value % 1000000000;
        }
        if carry > 0 {
            digits.push(carry);
        }
    }
    digits.iter().fold(digits.len() as u64, |h, x| (h * 31 + x) % 1000000007)
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
