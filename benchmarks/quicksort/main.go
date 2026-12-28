package main

import "fmt"

func quicksort(a []uint64) {
	if len(a) < 24 {
		for i := 1; i < len(a); i++ {
			x := a[i]
			j := i
			for ; j > 0 && a[j-1] > x; j-- {
				a[j] = a[j-1]
			}
			a[j] = x
		}
		return
	}
	middle := (len(a) - 1) / 2
	a[0], a[middle] = a[middle], a[0]
	pivot, rest, small := a[0], a[1:], 0
	for i, x := range rest {
		rest[i] = rest[small]
		rest[small] = x
		less := 0
		if x < pivot {
			less = 1
		}
		small += less
	}
	a[0], a[small] = a[small], a[0]
	quicksort(a[:small])
	quicksort(a[small+1:])
}

func solve(n uint64) uint64 {
	seed := uint64(42)
	a := make([]uint64, n+2)
	for i := range a {
		a[i] = next(&seed)
	}
	a[0] = 0
	quicksort(a[1 : n+1])
	return digest(a[:n+1])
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
