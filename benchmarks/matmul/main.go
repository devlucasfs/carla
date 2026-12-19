package main

import "fmt"

func solve(n uint64) uint64 {
	a := make([]uint64, n*n)
	b := make([]uint64, n*n)
	for i := uint64(0); i < n*n; i++ {
		a[i] = i%7 + 1
		b[i] = i%5 + 1
	}

	var total uint64
	for row := uint64(0); row < n; row++ {
		for col := uint64(0); col < n; col++ {
			var sum uint64
			for k := uint64(0); k < n; k++ {
				sum += a[row*n+k] * b[k*n+col]
			}
			total += sum ^ col
		}
	}
	return total
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
