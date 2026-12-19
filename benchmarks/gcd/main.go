package main

import "fmt"

func gcd(first uint64, second uint64) uint64 {
	a := first
	b := second
	for b != 0 {
		rest := a % b
		a = b
		b = rest
	}
	return a
}

func solve(n uint64) uint64 {
	total := uint64(0)
	i := uint64(1)
	for i <= n {
		j := uint64(1)
		for j <= n {
			total += gcd(i, j)
			j++
		}
		i++
	}
	return total
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
