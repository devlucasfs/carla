package main

import "fmt"

func next(seed uint64) uint64 {
	return (seed*1103515245 + 12345) % 2147483648
}

func solve(n uint64) uint64 {
	a := make([]uint64, n)
	b := make([]uint64, n)
	seed := uint64(42)
	for i := range a {
		seed = next(seed)
		a[i] = seed
	}
	for shift := 0; shift < 32; shift += 8 {
		var places [256]uint64
		for _, x := range a {
			places[x>>shift&255]++
		}
		sum := uint64(0)
		for i, many := range places {
			places[i] = sum
			sum += many
		}
		for _, x := range a {
			digit := x >> shift & 255
			b[places[digit]] = x
			places[digit]++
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
