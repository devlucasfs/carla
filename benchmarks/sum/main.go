package main

import "fmt"

func sum_of(a []uint64, size uint64) uint64 {
	total := uint64(0)
	i := uint64(0)
	for i < size {
		total += a[i]
		i++
	}
	return total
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
