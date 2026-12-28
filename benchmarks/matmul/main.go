package main

import "fmt"

func solve(n uint64) uint64 {
	a := make([]uint64, n*n)
	b := make([]uint64, n*n)
	for i := range a {
		a[i] = uint64(i)%7 + 1
		b[i] = uint64(i)%5 + 1
	}
	sums := make([]uint64, n)
	total := uint64(0)
	for row := uint64(0); row < n; row++ {
		clear(sums)
		for k, x := range a[row*n : (row+1)*n] {
			other := b[uint64(k)*n:][:len(sums)]
			for col := range sums {
				sums[col] += x * other[col]
			}
		}
		for col, sum := range sums {
			total += sum ^ uint64(col)
		}
	}
	return total
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
