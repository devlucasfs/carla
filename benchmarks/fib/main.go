package main

import "fmt"

func solve(n uint64) uint64 {
	if n < 2 {
		return n
	}
	return solve(n-1) + solve(n-2)
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
