package main

import "fmt"

func insertion_sort(a []uint64, size uint64) {
	i := uint64(1)
	for i < size {
		x := a[i]
		j := i
		for j > 0 && a[j-1] > x {
			a[j] = a[j-1]
			j -= 1
		}
		a[j] = x
		i++
	}
}

func fill(a []uint64, size uint64) {
	seed := uint64(42)
	i := uint64(0)
	for i < size {
		seed = (seed*1103515245 + 12345) % 2147483648
		a[i] = seed
		i++
	}
}

func digest(a []uint64, size uint64) uint64 {
	h := uint64(0)
	i := uint64(0)
	for i < size {
		h = (h*31 + a[i]) % 1000000007
		i++
	}
	return h
}

func solve(n uint64) uint64 {
	a := make([]uint64, n)
	fill(a, n)
	insertion_sort(a, n)
	return digest(a, n)
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
