package main

import "fmt"

func power(base uint64, exponent uint64, modulus uint64) uint64 {
	result := uint64(1)
	b := base % modulus
	e := exponent
	for e > 0 {
		if (e & 1) == 1 {
			result = (result * b) % modulus
		}
		b = (b * b) % modulus
		e = e >> 1
	}
	return result
}

func solve(n uint64) uint64 {
	total := uint64(0)
	i := uint64(1)
	for i <= n {
		total += power(i, 1000001, 1000003)
		i++
	}
	return total
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
