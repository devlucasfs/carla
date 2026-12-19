package main

import "fmt"

func solve(n uint64) uint64 {
	var best uint64
	for i := uint64(1); i <= n; i++ {
		x := i
		var steps uint64
		for x != 1 {
			if x%2 == 0 {
				x = x / 2
			} else {
				x = x*3 + 1
			}
			steps++
		}
		if steps > best {
			best = steps
		}
	}
	return best
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
