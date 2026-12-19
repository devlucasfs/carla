fn quicksort(a: &mut [u64], low: u64, high: u64) {
    if low < high {
        let pivot = a[((low + high) / 2) as usize];
        let mut i = low;
        let mut j = high;
        while i <= j {
            while a[i as usize] < pivot {
                i += 1;
            }
            while a[j as usize] > pivot {
                j -= 1;
            }
            if i <= j {
                let t = a[i as usize];
                a[i as usize] = a[j as usize];
                a[j as usize] = t;
                i += 1;
                j -= 1;
            }
        }
        quicksort(a, low, j);
        quicksort(a, i, high);
    }
}

fn fill(a: &mut [u64], size: u64) {
    let mut seed: u64 = 42;
    let mut i: u64 = 0;
    while i < size {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        a[i as usize] = seed;
        i += 1;
    }
}

fn digest(a: &mut [u64], size: u64) -> u64 {
    let mut h: u64 = 0;
    let mut i: u64 = 0;
    while i < size {
        h = (h * 31 + a[i as usize]) % 1000000007;
        i += 1;
    }
    h
}

fn solve(n: u64) -> u64 {
    let mut a = vec![0u64; (n + 2) as usize];
    fill(&mut a, n + 2);
    a[0] = 0;
    quicksort(&mut a, 1, n);
    digest(&mut a, n + 1)
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
