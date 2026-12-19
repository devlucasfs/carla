package main

import "fmt"

func solve(n uint64) uint64 {
	composite := make([]byte, n+1)
	var count uint64
	for i := uint64(2); i <= n; i++ {
		if composite[i] == 0 {
			count++
			for j := i * i; j <= n; j += i {
				composite[j] = 1
			}
		}
	}
	return count
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
