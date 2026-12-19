package main

import "fmt"

func solve(n uint64) uint64 {
	a := make([]byte, n+1)
	b := make([]byte, n+1)
	seed := uint64(42)
	i := uint64(0)
	for i < n {
		seed = (seed*1103515245 + 12345) % 2147483648
		a[i] = byte((seed >> 16) & 3)
		seed = (seed*1103515245 + 12345) % 2147483648
		b[i] = byte((seed >> 16) & 3)
		i++
	}
	row := make([]uint64, n+1)
	i = 0
	for i < n {
		diagonal := uint64(0)
		j := uint64(0)
		for j < n {
			above := row[j+1]
			if uint64(a[i]) == uint64(b[j]) {
				row[j+1] = diagonal + 1
			} else {
				if row[j] > above {
					row[j+1] = row[j]
				}
			}
			diagonal = above
			j++
		}
		i++
	}
	return row[n]
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
