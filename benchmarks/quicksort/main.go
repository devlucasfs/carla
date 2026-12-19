package main

import "fmt"

func quicksort(a []uint64, low uint64, high uint64) {
	if low < high {
		pivot := a[(low+high)/2]
		i := low
		j := high
		for i <= j {
			for a[i] < pivot {
				i++
			}
			for a[j] > pivot {
				j -= 1
			}
			if i <= j {
				t := a[i]
				a[i] = a[j]
				a[j] = t
				i++
				j -= 1
			}
		}
		quicksort(a, low, j)
		quicksort(a, i, high)
	}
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
	a := make([]uint64, n+2)
	fill(a, n+2)
	a[0] = 0
	quicksort(a, 1, n)
	return digest(a, n+1)
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
