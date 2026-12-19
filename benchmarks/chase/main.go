package main

import "fmt"

func solve(n uint64) uint64 {
	size := uint64(1048576)
	following := make([]uint64, size)
	i := uint64(0)
	for i < size {
		following[i] = i
		i++
	}
	seed := uint64(42)
	i = size - 1
	for i > 0 {
		seed = (seed*1103515245 + 12345) % 2147483648
		j := seed % i
		t := following[i]
		following[i] = following[j]
		following[j] = t
		i -= 1
	}
	at := uint64(0)
	total := uint64(0)
	steps := uint64(0)
	for steps < n {
		at = following[at]
		total += at
		steps++
	}
	return total
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
