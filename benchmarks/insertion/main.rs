// While eight numbers are bigger, all of them move at once
fn insertion_sort(a: &mut [u64]) {
    for i in 1..a.len() {
        let x = a[i];
        let mut j = i;
        while j >= 8 && a[j - 8] > x {
            a.copy_within(j - 8..j, j - 7);
            j -= 8;
        }
        while j > 0 && a[j - 1] > x {
            a[j] = a[j - 1];
            j -= 1;
        }
        a[j] = x;
    }
}

fn solve(n: u64) -> u64 {
    let mut seed = 42;
    let mut a: Vec<u64> = (0..n).map(|_| next(&mut seed)).collect();
    insertion_sort(&mut a);
    digest(&a)
}

fn next(seed: &mut u64) -> u64 {
    *seed = (*seed * 1103515245 + 12345) % 2147483648;
    *seed
}

fn digest(a: &[u64]) -> u64 {
    a.iter().fold(0, |h, x| (h * 31 + x) % 1000000007)
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
