package main

import "fmt"

func is_prime(x uint64) uint64 {
	d := uint64(3)
	for d*d <= x {
		if x%d == 0 {
			return 0
		}
		d += 2
	}
	return 1
}

func solve(n uint64) uint64 {
	count := uint64(1)
	i := uint64(3)
	for i <= n {
		count += is_prime(i)
		i += 2
	}
	return count
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
