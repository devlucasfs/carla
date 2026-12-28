package main

import "fmt"

// The tail calls are a loop, and one level of the recursion is inside each call
func ackermann(m uint64, x uint64) uint64 {
	for ; m > 0; m-- {
		if x == 0 {
			x = 1
			continue
		}
		x--
		k := m
		for ; k > 0; k-- {
			if x == 0 {
				x = 1
			} else {
				x = ackermann(k, x-1)
			}
		}
		x++
	}
	return x + 1
}

func solve(n uint64) uint64 {
	return ackermann(3, n)
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
