fn checksum(table: &[u64; 256], data: &[u8], seed: u64) -> u64 {
    data.iter().fold(seed, |crc, x| table[(crc as u8 ^ x) as usize] ^ (crc >> 8))
}

fn solve(n: u64) -> u64 {
    let mut table = [0; 256];
    for (i, entry) in table.iter_mut().enumerate() {
        *entry = (0..8).fold(i as u64, |v, _| if v & 1 == 1 { (v >> 1) ^ 3988292384 } else { v >> 1 });
    }
    let mut seed = 42;
    let data: Vec<u8> = (0..1048576).map(|_| (next(&mut seed) >> 16) as u8).collect();
    (0..n).fold(4294967295, |crc, _| checksum(&table, &data, crc))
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
