fn checksum(table: &mut [u64], data: &mut [u8], size: u64, seed: u64) -> u64 {
    let mut crc = seed;
    let mut i: u64 = 0;
    while i < size {
        crc = table[((crc ^ (data[i as usize] as u64)) & 255) as usize] ^ (crc >> 8);
        i += 1;
    }
    crc
}

fn solve(n: u64) -> u64 {
    let mut table = vec![0u64; 256];
    let mut i: u64 = 0;
    while i < 256 {
        let mut value = i;
        let mut bit: u64 = 0;
        while bit < 8 {
            if (value & 1) == 1 {
                value = (value >> 1) ^ 3988292384;
            } else {
                value = value >> 1;
            }
            bit += 1;
        }
        table[i as usize] = value;
        i += 1;
    }
    let size: u64 = 1048576;
    let mut data = vec![0u8; size as usize];
    let mut seed: u64 = 42;
    i = 0;
    while i < size {
        seed = (seed * 1103515245 + 12345) % 2147483648;
        data[i as usize] = ((seed >> 16) & 255) as u8;
        i += 1;
    }
    let mut crc: u64 = 4294967295;
    let mut rounds: u64 = 0;
    while rounds < n {
        crc = checksum(&mut table, &mut data, size, crc);
        rounds += 1;
    }
    crc
}
fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
