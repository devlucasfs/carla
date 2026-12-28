package main

import (
	"fmt"
	"math/bits"
)

const lanes = 4

// The odd number after x, and how many steps away: x * 3 + 1, and all of its halves at once
func step(x uint64) (uint64, uint64) {
	y := x*3 + 1
	zeros := uint64(bits.TrailingZeros64(y))
	return y >> (zeros & 63), zeros + 1
}

func first(i uint64) (uint64, uint64) {
	zeros := uint64(bits.TrailingZeros64(i))
	return i >> (zeros & 63), zeros
}

// Four numbers at a time: one that gets to 1 gives its place to the next number
func solve(n uint64) uint64 {
	var x, steps [lanes]uint64
	best, i, working := uint64(0), uint64(1), 0
	for k := range x {
		x[k] = 1
	}
	for {
		working = 0
		for k := range x {
			for x[k] == 1 && i <= n {
				best = max(best, steps[k])
				x[k], steps[k] = first(i)
				i++
			}
			if x[k] != 1 {
				next, more := step(x[k])
				x[k] = next
				steps[k] += more
				working++
			}
		}
		if working == 0 {
			break
		}
	}
	for _, s := range steps {
		best = max(best, s)
	}
	return best
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
