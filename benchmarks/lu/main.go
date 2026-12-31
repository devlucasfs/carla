package main

import "fmt"

func next(seed uint64) uint64 {
	return (seed*1103515245 + 12345) % 2147483648
}

func solve(n uint64) int64 {
	a := make([]float64, n*n)
	seed := uint64(42)
	for i := range a {
		seed = next(seed)
		a[i] = float64((seed>>16)%1000) / 1000
	}
	for i := range n {
		a[i*n+i] += float64(n)
	}
	for k := range n {
		top := a[k*n+k : (k+1)*n]
		for i := k + 1; i < n; i++ {
			row := a[i*n+k:][:len(top)]
			times := row[0] / top[0]
			row[0] = times
			for j := 1; j < len(top); j++ {
				row[j] -= times * top[j]
			}
		}
	}
	total := 0.0
	for i := range n {
		total += a[i*n+i]
	}
	return int64(total * 1e6)
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
