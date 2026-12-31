fn next(seed: u64) -> u64 {
    (seed * 1103515245 + 12345) % 2147483648
}

fn find(parent: &mut [u32], mut x: u32) -> u32 {
    while parent[x as usize] != x {
        let up = parent[parent[x as usize] as usize];
        parent[x as usize] = up;
        x = up;
    }
    x
}

fn solve(n: u64) -> u64 {
    let mut parent: Vec<u32> = (0..n as u32).collect();
    let mut size = vec![1u32; n as usize];
    let mut seed = 42;
    let mut groups = n;
    let mut biggest = 1;
    for _ in 0..n {
        seed = next(seed);
        let mut a = find(&mut parent, ((seed >> 4) % n) as u32);
        seed = next(seed);
        let mut b = find(&mut parent, ((seed >> 4) % n) as u32);
        if a != b {
            if size[a as usize] < size[b as usize] {
                std::mem::swap(&mut a, &mut b);
            }
            parent[b as usize] = a;
            size[a as usize] += size[b as usize];
            biggest = biggest.max(size[a as usize]);
            groups -= 1;
        }
    }
    groups * 10 + biggest as u64 % 10
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
