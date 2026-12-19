package main

import "fmt"

func solve(n uint64) uint64 {
	best := make([]uint64, n+1)
	seed := uint64(42)
	item := uint64(0)
	for item < 200 {
		seed = (seed*1103515245 + 12345) % 2147483648
		weight := (seed>>16)%100 + 1
		seed = (seed*1103515245 + 12345) % 2147483648
		value := (seed >> 16) % 1000
		c := n
		for c >= weight {
			candidate := best[c-weight] + value
			if candidate > best[c] {
				best[c] = candidate
			}
			c -= 1
		}
		item++
	}
	return best[n]
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
