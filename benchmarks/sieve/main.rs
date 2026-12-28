const BLOCK: usize = 1 << 18;

// The same marks, a part of the array at a time, so that it's in the cache
fn solve(n: u64) -> u64 {
    let n = n as usize;
    let mut composite = vec![0u8; n + 1];
    let mut primes: Vec<(usize, usize)> = Vec::new();      // the prime, and what it marks next
    let mut i = 2;
    while i * i <= n {
        if composite[i] == 0 {
            let mut j = i * i;
            while j * j <= n { composite[j] = 1; j += i; }
            primes.push((i, i * i));
        }
        i += 1;
    }
    let mut start = 0;
    while start <= n {
        let end = (start + BLOCK).min(n + 1);
        for (p, next) in &mut primes {
            let mut j = *next;
            while j < end { composite[j] = 1; j += *p; }
            *next = j;
        }
        start = end;
    }
    composite[2.min(n + 1)..].iter().filter(|c| **c == 0).count() as u64
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
