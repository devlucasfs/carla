package main

import "fmt"

func sift_down(a []uint64, start uint64, size uint64) {
	root := start
	x := a[root]
	child := root*2 + 1
	for child < size {
		if child+1 < size && a[child] < a[child+1] {
			child++
		}
		if a[child] <= x {
			break
		}
		a[root] = a[child]
		root = child
		child = root*2 + 1
	}
	a[root] = x
}

func fill(a []uint64, size uint64) {
	seed := uint64(42)
	i := uint64(0)
	for i < size {
		seed = (seed*1103515245 + 12345) % 2147483648
		a[i] = seed
		i++
	}
}

func digest(a []uint64, size uint64) uint64 {
	h := uint64(0)
	i := uint64(0)
	for i < size {
		h = (h*31 + a[i]) % 1000000007
		i++
	}
	return h
}

func solve(n uint64) uint64 {
	a := make([]uint64, n)
	fill(a, n)
	i := n / 2
	for i > 0 {
		i -= 1
		sift_down(a, i, n)
	}
	end := n
	for end > 1 {
		end -= 1
		t := a[0]
		a[0] = a[end]
		a[end] = t
		sift_down(a, 0, end)
	}
	return digest(a, n)
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
