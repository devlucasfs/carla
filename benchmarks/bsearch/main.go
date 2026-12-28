package main

import "fmt"

const lanes = 16

// 16 searches at a time: while one waits for the memory, the others go on
func places(a []uint64, x *[lanes]uint64, many int) uint64 {
	var low [lanes]int
	for left := len(a); left > 1; {
		half := left / 2
		for k := range low {
			at := low[k]
			if a[at+half-1] < x[k] {
				at += half
			}
			low[k] = at
		}
		left -= half
	}
	total := uint64(0)
	for k := range many {
		total += uint64(low[k])
		if a[low[k]] < x[k] {
			total++
		}
	}
	return total
}

func solve(n uint64) uint64 {
	a := make([]uint64, 1048576)
	for i := range a {
		a[i] = uint64(i) * 2048
	}
	seed, total := uint64(42), uint64(0)
	for i := uint64(0); i < n; i += lanes {
		var x [lanes]uint64
		many := int(min(lanes, n-i))
		for k := range many {
			x[k] = next(&seed)
		}
		total += places(a, &x, many)
	}
	return total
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
