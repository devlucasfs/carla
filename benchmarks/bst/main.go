package main

import "fmt"

func next(seed uint64) uint64 {
	return (seed*1103515245 + 12345) % 2147483648
}

type Node struct{ key, left, right uint64 }

func solve(n uint64) uint64 {
	nodes := make([]Node, n+2)
	seed := next(42)
	used := uint64(1)
	nodes[1].key = seed
	for i := uint64(1); i < n; i++ {
		seed = next(seed)
		at := uint64(1)
		for {
			node := &nodes[at]
			if node.key == seed {
				break
			}
			side := &node.right
			if seed < node.key {
				side = &node.left
			}
			at = *side
			if at == 0 {
				used++
				*side = used
				nodes[used].key = seed
				break
			}
		}
	}
	total := uint64(0)
	for i := uint64(0); i < n; i++ {
		seed = next(seed)
		at := uint64(1)
		for at != 0 {
			node := &nodes[at]
			total++
			if node.key == seed {
				break
			}
			if seed < node.key {
				at = node.left
			} else {
				at = node.right
			}
		}
	}
	return total + used
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
