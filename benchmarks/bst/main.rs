fn next(seed: u64) -> u64 {
    (seed * 1103515245 + 12345) % 2147483648
}

#[derive(Clone, Default)]
struct Node {
    key: u64,
    left: usize,
    right: usize,
}

fn solve(n: u64) -> usize {
    let mut nodes = Vec::with_capacity(n as usize + 1);
    let mut seed = next(42);
    nodes.push(Node::default());
    nodes.push(Node { key: seed, left: 0, right: 0 });
    for _ in 1..n {
        seed = next(seed);
        let fresh = nodes.len();
        let mut at = 1;
        loop {
            let node = &mut nodes[at];
            if node.key == seed {
                break;
            }
            let side = if seed < node.key { &mut node.left } else { &mut node.right };
            at = *side;
            if at == 0 {
                *side = fresh;
                nodes.push(Node { key: seed, left: 0, right: 0 });
                break;
            }
        }
    }
    let mut total = 0;
    for _ in 0..n {
        seed = next(seed);
        let mut at = 1;
        while at != 0 {
            let node = &nodes[at];
            total += 1;
            if node.key == seed {
                break;
            }
            at = if seed < node.key { node.left } else { node.right };
        }
    }
    total + nodes.len() - 1
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
