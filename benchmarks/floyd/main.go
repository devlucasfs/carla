package main

import "fmt"

func solve(n uint64) uint64 {
	dist := make([]uint64, n*n)
	seed := uint64(42)
	i := uint64(0)
	for i < n*n {
		seed = (seed*1103515245 + 12345) % 2147483648
		dist[i] = (seed>>16)%10000 + 1
		i++
	}
	k := uint64(0)
	for k < n {
		i = 0
		for i < n {
			first := dist[i*n+k]
			j := uint64(0)
			for j < n {
				through := first + dist[k*n+j]
				if through < dist[i*n+j] {
					dist[i*n+j] = through
				}
				j++
			}
			i++
		}
		k++
	}
	total := uint64(0)
	i = 0
	for i < n*n {
		total += dist[i]
		i++
	}
	return total
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
