package main

import "fmt"

// First the three rows together, and then three of those: less sums for each place
func step(now []uint8, after []uint8, three []uint8, side int) {
	for y := 1; y < side-1; y++ {
		up := now[(y-1)*side:][:len(three)]
		mid := now[y*side:][:len(three)]
		down := now[(y+1)*side:][:len(three)]
		out := after[y*side:][:len(three)]
		for x := range three {
			three[x] = up[x] + mid[x] + down[x]
		}
		for x := 1; x < len(three)-1; x++ {
			around := three[x-1] + three[x] + three[x+1] - mid[x]
			out[x] = ((around | mid[x]) ^ 3 - 1) >> 7 // 1 if it's 3
		}
	}
}

func solve(n uint64) uint64 {
	const side = 512
	a := make([]uint8, side*side)
	b := make([]uint8, side*side)
	three := make([]uint8, side)
	seed := uint64(42)
	for i := range a {
		a[i] = uint8(next(&seed) >> 16 & 1)
	}
	for generation := uint64(0); generation < n; generation++ {
		step(a, b, three, side)
		step(b, a, three, side)
	}
	alive := uint64(0)
	for _, x := range a {
		alive += uint64(x)
	}
	return alive
}

func next(seed *uint64) uint64 {
	*seed = (*seed*1103515245 + 12345) % 2147483648
	return *seed
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
