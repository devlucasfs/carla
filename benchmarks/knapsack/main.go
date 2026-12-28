package main

import "fmt"

const block = 1 << 14

// An item only reads what is up to 100 places below, so in each part it starts a bit lower than the one before
func item(best []uint64, from int, to int, weight int, value uint64) {
	for c := to - 1; c >= max(from, weight); c-- {
		best[c] = max(best[c], best[c-weight]+value)
	}
}

// The array in parts that fit in the cache, from the highest: 20 items go through each one
func solve(n uint64) uint64 {
	size := int(n) + 1
	best := make([]uint64, size)
	var weights [200]int
	var values [200]uint64
	seed := uint64(42)
	for k := range weights {
		weights[k] = int(next(&seed)>>16)%100 + 1
		values[k] = (next(&seed) >> 16) % 1000
	}
	for group := 0; group < 200; group += 20 {
		top := size
		for start := size - block; ; start -= block {
			for k := range 20 {
				from, to := 0, size
				if start > 0 {
					from = min(start+100*k, size)
				}
				if top != size {
					to = min(top+100*k, size)
				}
				item(best, from, to, weights[group+k], values[group+k])
			}
			if start <= 0 {
				break
			}
			top = start
		}
	}
	return best[n]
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
