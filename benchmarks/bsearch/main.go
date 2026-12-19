package main

import "fmt"

func lower_bound(a []uint64, size uint64, x uint64) uint64 {
	low := uint64(0)
	high := size
	for low < high {
		middle := (low + high) / 2
		if a[middle] < x {
			low = middle + 1
		} else {
			high = middle
		}
	}
	return low
}

func solve(n uint64) uint64 {
	size := uint64(1048576)
	a := make([]uint64, size)
	i := uint64(0)
	for i < size {
		a[i] = i * 2048
		i++
	}
	total := uint64(0)
	seed := uint64(42)
	i = 0
	for i < n {
		seed = (seed*1103515245 + 12345) % 2147483648
		total += lower_bound(a, size, seed)
		i++
	}
	return total
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
