package main

import "fmt"

func takeuchi(x uint64, y uint64, z uint64) uint64 {
	if y >= x {
		return z
	}
	return takeuchi(takeuchi(x-1, y, z), takeuchi(y-1, z, x), takeuchi(z-1, x, y))
}

func solve(n uint64) uint64 {
	return takeuchi(n*3+50, n*2+50, n+50)
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
