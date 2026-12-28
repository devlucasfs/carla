package main

import "fmt"

// Eight totals at a time: none of them waits for the others
func sum_of(a []uint64, size uint64) uint64 {
	var t0, t1, t2, t3, t4, t5, t6, t7 uint64
	a = a[:size]
	for ; len(a) >= 8; a = a[8:] {
		t0 += a[0]
		t1 += a[1]
		t2 += a[2]
		t3 += a[3]
		t4 += a[4]
		t5 += a[5]
		t6 += a[6]
		t7 += a[7]
	}
	for _, x := range a {
		t0 += x
	}
	return t0 + t1 + t2 + t3 + t4 + t5 + t6 + t7
}

func solve(n uint64) uint64 {
	size := uint64(2048)
	a := make([]uint64, size)
	total := uint64(0)
	rounds := uint64(0)
	for rounds < n {
		a[rounds%size] = rounds
		total += sum_of(a, size) % 1000
		rounds++
	}
	return total
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
