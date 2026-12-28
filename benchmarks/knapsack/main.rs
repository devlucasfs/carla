const BLOCK: usize = 1 << 14;

// The array in parts that fit in the cache: 20 items go through each one. An item only
// reads what is up to 100 places below, so each of them starts a bit lower than the one before
#[inline(always)]
fn item(best: &mut [u64], from: usize, to: usize, weight: usize, value: u64) {
    let from = from.max(weight);
    if from >= to { return; }
    for c in (from..to).rev() { let with = best[c - weight] + value; if with > best[c] { best[c] = with; } }
}

fn solve(n: u64) -> u64 {
    let size = n as usize + 1;
    let mut best = vec![0u64; size];
    let mut seed = 42;
    let items: Vec<(usize, u64)> = (0..200).map(|_| {
        let weight = (next(&mut seed) >> 16) % 100 + 1;
        (weight as usize, (next(&mut seed) >> 16) % 1000)
    }).collect();
    for group in items.chunks(20) {
        // the highest part first: the item k has everything from `top` + 100 * k done
        let mut top = size;
        let mut start = size as isize - BLOCK as isize;
        loop {
            for (k, (weight, value)) in group.iter().enumerate() {
                let up = |x: isize| (x + 100 * k as isize).clamp(0, size as isize) as usize;
                let to = if top == size { size } else { up(top as isize) };
                item(&mut best, if start <= 0 { 0 } else { up(start) }, to, *weight, *value);
            }
            if start <= 0 { break; }
            top = start as usize;
            start -= BLOCK as isize;
        }
    }
    best[size - 1]
}

fn next(seed: &mut u64) -> u64 {
    *seed = (*seed * 1103515245 + 12345) & 0x7fff_ffff;
    *seed
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
