package main

import "fmt"

// While eight numbers are bigger, all of them move at once
func insertionSort(a []uint64) {
	for i := 1; i < len(a); i++ {
		x := a[i]
		j := i
		for j >= 8 && a[j-8] > x {
			copy(a[j-7:j+1], a[j-8:j])
			j -= 8
		}
		for j > 0 && a[j-1] > x {
			a[j] = a[j-1]
			j--
		}
		a[j] = x
	}
}

func solve(n uint64) uint64 {
	seed := uint64(42)
	a := make([]uint64, n)
	for i := range a {
		a[i] = next(&seed)
	}
	insertionSort(a)
	return digest(a)
}

func next(seed *uint64) uint64 {
	*seed = (*seed*1103515245 + 12345) % 2147483648
	return *seed
}

func digest(a []uint64) uint64 {
	h := uint64(0)
	for _, x := range a {
		h = (h*31 + x) % 1000000007
	}
	return h
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
