package main

import "fmt"

func step(now []byte, after []byte, side uint64) {
	y := uint64(1)
	for y < side-1 {
		x := uint64(1)
		for x < side-1 {
			at := y*side + x
			around := uint64(now[at-side-1]) + uint64(now[at-side]) + uint64(now[at-side+1]) + uint64(now[at-1]) + uint64(now[at+1]) + uint64(now[at+side-1]) + uint64(now[at+side]) + uint64(now[at+side+1])
			if around == 3 || (around == 2 && uint64(now[at]) == 1) {
				after[at] = 1
			} else {
				after[at] = 0
			}
			x++
		}
		y++
	}
}

func solve(n uint64) uint64 {
	side := uint64(512)
	a := make([]byte, side*side)
	b := make([]byte, side*side)
	seed := uint64(42)
	i := uint64(0)
	for i < side*side {
		seed = (seed*1103515245 + 12345) % 2147483648
		a[i] = byte((seed >> 16) & 1)
		i++
	}
	generation := uint64(0)
	for generation < n {
		step(a, b, side)
		step(b, a, side)
		generation++
	}
	alive := uint64(0)
	i = 0
	for i < side*side {
		alive += uint64(a[i])
		i++
	}
	return alive
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
