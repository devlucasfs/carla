package main

import "fmt"

// Four divisors at a time: one after the root changes nothing. The quotient of numbers with less than 53 bits is exact enough with a float
func isPrime(x uint64) bool {
	if x < 11 {
		return x != 9
	}
	all := float64(x)
	for d := 3.0; d*d <= all; d += 8 {
		a, b, c, e := all/d, all/(d+2), all/(d+4), all/(d+6)
		if float64(int64(a))*d == all || float64(int64(b))*(d+2) == all || float64(int64(c))*(d+4) == all || float64(int64(e))*(d+6) == all {
			return false
		}
	}
	return true
}

func solve(n uint64) uint64 {
	count := uint64(1)
	for i := uint64(3); i <= n; i += 2 {
		if isPrime(i) {
			count++
		}
	}
	return count
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
