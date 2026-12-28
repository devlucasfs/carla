package main

import "fmt"

func root(x float64) float64 {
	r := x
	if x < 1 {
		r = 1
	}
	for {
		next := 0.5 * (r + x/r)
		if next >= r {
			return r
		}
		r = next
	}
}

var pairs = [10][2]int{{0, 7}, {0, 14}, {0, 21}, {0, 28}, {7, 14}, {7, 21}, {7, 28}, {14, 21}, {14, 28}, {21, 28}}

// The places don't change until the end of a step, so the ten roots are made at the same time
func roots(x *[10]float64) [10]float64 {
	r := *x
	for k := range r {
		r[k] = max(r[k], 1)
	}
	for again := true; again; {
		again = false
		for k := range r {
			next := 0.5 * (r[k] + x[k]/r[k])
			if next < r[k] { // one that is ready stays as it is
				r[k] = next
				again = true
			}
		}
	}
	return r
}

func advance(b *[35]float64, dt float64) {
	var d [10][3]float64
	var dd [10]float64
	for k, p := range pairs {
		i, j := p[0], p[1]
		d[k] = [3]float64{b[i] - b[j], b[i+1] - b[j+1], b[i+2] - b[j+2]}
		dd[k] = d[k][0]*d[k][0] + d[k][1]*d[k][1] + d[k][2]*d[k][2]
	}
	r := roots(&dd)
	for k, p := range pairs {
		i, j := p[0], p[1]
		mag := dt / (dd[k] * r[k])
		mi := b[i+6] * mag
		mj := b[j+6] * mag
		b[i+3] -= d[k][0] * mj
		b[i+4] -= d[k][1] * mj
		b[i+5] -= d[k][2] * mj
		b[j+3] += d[k][0] * mi
		b[j+4] += d[k][1] * mi
		b[j+5] += d[k][2] * mi
	}
	for i := 0; i < 35; i += 7 {
		b[i] += dt * b[i+3]
		b[i+1] += dt * b[i+4]
		b[i+2] += dt * b[i+5]
	}
}

func energy(b *[35]float64) float64 {
	var e float64
	for i := 0; i < 35; i += 7 {
		vx, vy, vz := b[i+3], b[i+4], b[i+5]
		e += 0.5 * b[i+6] * (vx*vx + vy*vy + vz*vz)
		for j := i + 7; j < 35; j += 7 {
			dx := b[i] - b[j]
			dy := b[i+1] - b[j+1]
			dz := b[i+2] - b[j+2]
			e -= b[i+6] * b[j+6] / root(dx*dx+dy*dy+dz*dz)
		}
	}
	return e
}

func solve(n uint64) int64 {
	b := [35]float64{
		0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 39.47841760435743,
		4.841431442464721, -1.1603200440274284, -0.10362204447112311, 0.606326392995832, 2.81198684491626, -0.02521836165988763, 0.03769367487038949,
		8.34336671824458, 4.124798564124305, -0.403523417114321, -1.0107743461787924, 1.8256623712304119, 0.008415761376584154, 0.011286326131968767,
		12.894369562139131, -15.111151401698631, -0.22330757889265573, 1.0827910064415354, 0.8687130181696082, -0.010832637401363636, 0.0017237240570597112,
		15.379697114850917, -25.919314609987964, 0.17925877295037118, 0.979090732243898, 0.5946989986476761, -0.034755955504078104, 0.0020336868699246304,
	}
	for step := uint64(0); step < n; step++ {
		advance(&b, 0.01)
	}
	return int64(energy(&b) * 1e15)
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
