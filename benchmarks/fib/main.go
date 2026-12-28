package main

import "fmt"

// The second call is a loop, and a call that would only answer isn't made
func solve(n uint64) uint64 {
	total := uint64(0)
	for n >= 2 {
		if n-1 < 2 {
			total += n - 1
		} else {
			total += solve(n - 1)
		}
		n -= 2
	}
	return total + n
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
