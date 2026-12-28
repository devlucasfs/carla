package main

import "fmt"

func solve(n uint64) uint64 {
	seed := uint64(42)
	dist := make([]uint64, n*n)
	for i := range dist {
		dist[i] = (next(&seed)>>16)%10000 + 1
	}
	for k := uint64(0); k < n; k++ {
		through := dist[k*n : (k+1)*n]
		for i := uint64(0); i < n; i++ {
			row := dist[i*n : (i+1)*n][:len(through)]
			first := row[k]
			for j, second := range through {
				row[j] = min(row[j], first+second)
			}
		}
	}
	total := uint64(0)
	for _, d := range dist {
		total += d
	}
	return total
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
