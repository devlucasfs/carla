struct Code {
    op: u64,
    a: usize,
    b: usize,
    to: usize,
}

fn execute(code: &[Code], r: &mut [u64]) -> u64 {
    let mut at = 0;
    loop {
        let &Code { op, a, b, to } = &code[at];
        at += 1;
        match op {
            0 => return r[a],
            1 => r[a] = r[b],
            2 => r[a] = r[a].wrapping_add(r[b]),
            3 => r[a] = r[a].wrapping_mul(r[b]),
            4 => r[a] ^= r[b],
            5 => r[a] >>= r[b] & 63,
            _ => {
                if r[a] < r[b] {
                    at = to
                }
            }
        }
    }
}

fn solve(n: u64) -> u64 {
    let code: Vec<Code> = [(3, 2, 4), (2, 2, 0), (1, 5, 2), (5, 5, 6), (4, 2, 5), (2, 0, 3), (6, 0, 1), (0, 2, 0)]
        .iter()
        .map(|&(op, a, b)| Code { op, a, b, to: 0 })
        .collect();
    let mut r = vec![0, n, 0, 1, 31, 0, 13, 0];
    execute(&code, &mut r)
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
