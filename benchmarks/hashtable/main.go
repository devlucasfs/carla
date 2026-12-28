package main

import "fmt"

type slot struct {
	key, count uint64
}

func slotOf(slots []slot, key uint64) *slot {
	mask := uint64(len(slots) - 1)
	at := ((key * 2654435769) >> 15) & mask
	for slots[at].key != 0 && slots[at].key != key {
		at = (at + 1) & mask
	}
	return &slots[at]
}

func solve(n uint64) uint64 {
	slots := make([]slot, 1048576)
	seed := uint64(42)
	for i := uint64(0); i < n; i++ {
		key := (next(&seed)>>8)%500000 + 1
		s := slotOf(slots, key)
		s.key = key
		s.count++
	}
	total := uint64(0)
	for i := range slots {
		total += slots[i].count * slots[i].count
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
