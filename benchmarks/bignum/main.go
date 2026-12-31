package main

import "fmt"

func solve(n uint64) uint64 {
	digits := []uint64{1}
	for x := uint64(2); x <= n; x++ {
		carry := uint64(0)
		for i, digit := range digits {
			value := digit*x + carry
			carry = value / 1000000000
			digits[i] = value % 1000000000
		}
		if carry > 0 {
			digits = append(digits, carry)
		}
	}
	h := uint64(len(digits))
	for _, x := range digits {
		h = (h*31 + x) % 1000000007
	}
	return h
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
