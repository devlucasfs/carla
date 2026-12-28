#[derive(Clone, Default)]
struct Slot {
    key: u64,
    count: u64,
}

fn slot_of(slots: &mut [Slot], key: u64) -> &mut Slot {
    let mask = slots.len() - 1;
    let mut at = (key * 2654435769 >> 15) as usize & mask;
    while slots[at].key != 0 && slots[at].key != key {
        at = (at + 1) & mask;
    }
    &mut slots[at]
}

fn solve(n: u64) -> u64 {
    let mut slots = vec![Slot::default(); 1048576];
    let mut seed = 42;
    for _ in 0..n {
        let key = (next(&mut seed) >> 8) % 500000 + 1;
        let slot = slot_of(&mut slots, key);
        slot.key = key;
        slot.count += 1;
    }
    slots.iter().map(|slot| slot.count * slot.count).sum()
}

fn next(seed: &mut u64) -> u64 {
    *seed = (*seed * 1103515245 + 12345) % 2147483648;
    *seed
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
