package main

import "fmt"

// A place without free columns has no call
func place(free uint64, cols uint64, left uint64, right uint64, full uint64) uint64 {
	count := uint64(0)
	for free != 0 {
		bit := free & -free
		free ^= bit
		c, l, r := cols|bit, (left|bit)<<1, (right|bit)>>1
		next := full &^ (c | l | r)
		if next != 0 {
			count += place(next, c, l, r, full)
		} else if c == full {
			count++
		}
	}
	return count
}

func solve(n uint64) uint64 {
	full := uint64(1)<<n - 1
	return place(full, 0, 0, 0, full)
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
