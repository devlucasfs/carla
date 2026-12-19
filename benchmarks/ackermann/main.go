package main

import "fmt"

func ackermann(m uint64, x uint64) uint64 {
	if m == 0 {
		return x + 1
	}
	if x == 0 {
		return ackermann(m-1, 1)
	}
	return ackermann(m-1, ackermann(m, x-1))
}

func solve(n uint64) uint64 {
	return ackermann(3, n)
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
