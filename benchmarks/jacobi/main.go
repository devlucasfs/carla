package main

import "fmt"

func solve(n uint64) int64 {
	a := make([]float64, n*n)
	b := make([]float64, n*n)
	for i := range n {
		a[i], b[i] = 100, 100
	}
	for range 100 {
		for y := uint64(1); y+1 < n; y++ {
			above := a[(y-1)*n:][:n]
			row := a[y*n:][:n]
			below := a[(y+1)*n:][:n]
			to := b[y*n:][:n]
			for x := uint64(1); x+1 < n; x++ {
				to[x] = 0.25 * (above[x] + below[x] + row[x-1] + row[x+1])
			}
		}
		a, b = b, a
	}
	total := 0.0
	for _, x := range a {
		total += x
	}
	return int64(total * 1e6)
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
