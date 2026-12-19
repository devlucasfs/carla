package main

import "fmt"

func slot_of(keys []uint64, mask uint64, key uint64) uint64 {
	at := ((key * 2654435769) >> 15) & mask
	for keys[at] != 0 && keys[at] != key {
		at = (at + 1) & mask
	}
	return at
}

func solve(n uint64) uint64 {
	size := uint64(1048576)
	keys := make([]uint64, size)
	counts := make([]uint64, size)
	seed := uint64(42)
	i := uint64(0)
	for i < n {
		seed = (seed*1103515245 + 12345) % 2147483648
		key := (seed>>8)%500000 + 1
		at := slot_of(keys, size-1, key)
		keys[at] = key
		counts[at] = counts[at] + 1
		i++
	}
	total := uint64(0)
	i = 0
	for i < size {
		total += counts[i] * counts[i]
		i++
	}
	return total
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
