// The second call is a loop, and a call that would only answer isn't made. With more than this inside each call, LLVM
// sees that some of them are the same and makes them once: that is another algorithm
#[inline(always)]
fn ask(n: u64) -> u64 {
    if n < 2 { n } else { solve(n) }
}

fn solve(mut n: u64) -> u64 {
    let mut total = 0;
    while n >= 2 {
        total += ask(n - 1);
        n -= 2;
    }
    total + n
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
