package main

import "fmt"

func solve(n uint64) uint64 {
	seed := uint64(42)
	a := make([]uint8, n)
	b := make([]uint8, n)
	for i := range a {
		a[i] = uint8(next(&seed) >> 16 & 3)
		b[i] = uint8(next(&seed) >> 16 & 3)
	}
	row := make([]uint64, n)
	for _, x := range a {
		diagonal, left := uint64(0), uint64(0)
		other := b[:len(row)]
		for j, above := range row {
			left = max(left, above)
			if x == other[j] {
				left = diagonal + 1
			}
			row[j] = left
			diagonal = above
		}
	}
	return row[n-1]
}

func next(seed *uint64) uint64 {
	*seed = (*seed*1103515245 + 12345) % 2147483648
	return *seed
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
