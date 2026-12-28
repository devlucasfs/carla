fn root(x: f64) -> f64 {
    let mut r = if x < 1.0 { 1.0 } else { x };
    loop {
        let next = 0.5 * (r + x / r);
        if next >= r {
            return r;
        }
        r = next;
    }
}

// The places don't change until the end of a step, so the ten roots are made at the same time
#[inline(always)]
fn roots(x: &[f64; 12]) -> [f64; 12] {
    let mut r: [f64; 12] = std::array::from_fn(|k| if x[k] < 1.0 { 1.0 } else { x[k] });
    loop {
        let mut again = 0u64;
        for k in 0..12 {
            let next = 0.5 * (r[k] + x[k] / r[k]);
            let less = next < r[k];                         // one that is ready stays as it is
            r[k] = if less { next } else { r[k] };
            again |= less as u64;
        }
        if again == 0 { return r; }
    }
}

const PAIRS: [(usize, usize); 10] = [(0, 7), (0, 14), (0, 21), (0, 28), (7, 14), (7, 21), (7, 28), (14, 21), (14, 28), (21, 28)];

#[inline(always)]
fn advance(b: &mut [f64; 35], dt: f64) {
    let (mut d, mut dd) = ([[0.0; 12]; 3], [1.0; 12]);
    for (k, (i, j)) in PAIRS.iter().copied().enumerate() {
        for c in 0..3 { d[c][k] = b[i + c] - b[j + c]; }
    }
    for k in 0..10 { dd[k] = d[0][k] * d[0][k] + d[1][k] * d[1][k] + d[2][k] * d[2][k]; }
    let r = roots(&dd);
    let mut mag = [0.0; 12];
    for k in 0..12 { mag[k] = dt / (dd[k] * r[k]); }
    for (k, (i, j)) in PAIRS.iter().copied().enumerate() {
        let (mi, mj) = (b[i + 6] * mag[k], b[j + 6] * mag[k]);
        for c in 0..3 {
            b[i + 3 + c] -= d[c][k] * mj;
            b[j + 3 + c] += d[c][k] * mi;
        }
    }
    for i in (0..35).step_by(7) {
        for c in 0..3 { b[i + c] += dt * b[i + 3 + c]; }
    }
}

fn energy(b: &[f64; 35]) -> f64 {
    let mut e = 0.0;
    for i in (0..35).step_by(7) {
        let (vx, vy, vz) = (b[i + 3], b[i + 4], b[i + 5]);
        e += 0.5 * b[i + 6] * (vx * vx + vy * vy + vz * vz);
        for j in (i + 7..35).step_by(7) {
            let dx = b[i] - b[j];
            let dy = b[i + 1] - b[j + 1];
            let dz = b[i + 2] - b[j + 2];
            e -= b[i + 6] * b[j + 6] / root(dx * dx + dy * dy + dz * dz);
        }
    }
    e
}

fn solve(n: u64) -> i64 {
    #[rustfmt::skip]
    let mut b = [
        0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 39.47841760435743,
        4.841431442464721, -1.1603200440274284, -0.10362204447112311, 0.606326392995832, 2.81198684491626, -0.02521836165988763, 0.03769367487038949,
        8.34336671824458, 4.124798564124305, -0.403523417114321, -1.0107743461787924, 1.8256623712304119, 0.008415761376584154, 0.011286326131968767,
        12.894369562139131, -15.111151401698631, -0.22330757889265573, 1.0827910064415354, 0.8687130181696082, -0.010832637401363636, 0.0017237240570597112,
        15.379697114850917, -25.919314609987964, 0.17925877295037118, 0.979090732243898, 0.5946989986476761, -0.034755955504078104, 0.0020336868699246304,
    ];
    for _ in 0..n {
        advance(&mut b, 0.01);
    }
    (energy(&b) * 1e15) as i64
}

fn main() {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    println!("{}", solve(line.trim().parse().unwrap()));
}
