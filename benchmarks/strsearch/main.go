package main

import "fmt"

const length = 12

func countMatches(text []uint8, pattern [length]uint8) uint64 {
	count := uint64(0)
	for i := 0; i+length <= len(text); i++ {
		if [length]uint8(text[i:i+length]) == pattern {
			count++
		}
	}
	return count
}

func solve(n uint64) uint64 {
	seed := uint64(42)
	text := make([]uint8, 1048576)
	for i := range text {
		text[i] = uint8(next(&seed)>>16&1) + 97
	}
	total := uint64(0)
	for round := uint64(0); round < n; round++ {
		total += countMatches(text, [length]uint8(text[round*1000:][:length]))
	}
	return total
}

func next(seed *uint64) uint64 {
	*seed = (*seed*1103515245 + 12345) % 2147483648
	return *seed
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
