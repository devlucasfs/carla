package main

import "fmt"

func next(seed uint64) uint64 {
	return (seed*1103515245 + 12345) % 2147483648
}

func find(parent []uint32, x uint32) uint32 {
	for parent[x] != x {
		up := parent[parent[x]]
		parent[x] = up
		x = up
	}
	return x
}

func solve(n uint64) uint64 {
	parent := make([]uint32, n)
	size := make([]uint32, n)
	for i := range parent {
		parent[i] = uint32(i)
		size[i] = 1
	}
	seed := uint64(42)
	groups := n
	biggest := uint32(1)
	for range n {
		seed = next(seed)
		a := find(parent, uint32((seed>>4)%n))
		seed = next(seed)
		b := find(parent, uint32((seed>>4)%n))
		if a != b {
			if size[a] < size[b] {
				a, b = b, a
			}
			parent[b] = a
			size[a] += size[b]
			biggest = max(biggest, size[a])
			groups--
		}
	}
	return groups*10 + uint64(biggest)%10
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
