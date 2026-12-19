package main

import "fmt"

func place(full uint64, cols uint64, left uint64, right uint64) uint64 {
	if cols == full {
		return 1
	}
	count := uint64(0)
	free := full ^ (full & (cols | left | right))
	for free != 0 {
		bit := free ^ (free & (free - 1))
		free = free ^ bit
		count += place(full, cols|bit, ((left|bit)<<1)&full, (right|bit)>>1)
	}
	return count
}

func solve(n uint64) uint64 {
	full := (uint64(1) << n) - 1
	return place(full, 0, 0, 0)
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
