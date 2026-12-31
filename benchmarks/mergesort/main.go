package main

import "fmt"

func next(seed uint64) uint64 {
	return (seed*1103515245 + 12345) % 2147483648
}

func merge(left, right, to []uint64) {
	i, j, k := 0, 0, 0
	for i < len(left) && j < len(right) {
		a, b := left[i], right[j]
		second := 0
		if b < a {
			second = 1
		}
		to[k] = min(a, b)
		j += second
		i += 1 - second
		k++
	}
	k += copy(to[k:], left[i:])
	copy(to[k:], right[j:])
}

func solve(n uint64) uint64 {
	a := make([]uint64, n)
	b := make([]uint64, n)
	seed := uint64(42)
	for i := range a {
		seed = next(seed)
		a[i] = seed
	}
	for width := uint64(1); width < n; width *= 2 {
		for i := uint64(0); i < n; i += width * 2 {
			middle, end := min(i+width, n), min(i+width*2, n)
			merge(a[i:middle], a[middle:end], b[i:end])
		}
		a, b = b, a
	}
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
