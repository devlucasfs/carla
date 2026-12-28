package main

import "fmt"

const lanes = 8
const modulus = 1000003

// Eight powers at a time: none of them waits for the others
func powers(b *[lanes]uint64, exponent uint64) uint64 {
	result := [lanes]uint64{1, 1, 1, 1, 1, 1, 1, 1}
	for k := range b {
		b[k] %= modulus
	}
	for e := exponent; e > 0; e >>= 1 {
		if e&1 == 1 {
			for k := range b {
				result[k] = result[k] * b[k] % modulus
			}
		}
		for k := range b {
			b[k] = b[k] * b[k] % modulus
		}
	}
	total := uint64(0)
	for _, r := range result {
		total += r
	}
	return total
}

func solve(n uint64) uint64 {
	total := uint64(0)
	for i := uint64(1); i <= n; i += lanes {
		var b [lanes]uint64 // what is after `n` stays 0, and so does its power
		for k := range b {
			if i+uint64(k) <= n {
				b[k] = i + uint64(k)
			}
		}
		total += powers(&b, 1000001)
	}
	return total
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
