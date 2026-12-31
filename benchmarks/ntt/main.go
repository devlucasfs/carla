package main

import "fmt"

func next(seed uint64) uint64 {
	return (seed*1103515245 + 12345) % 2147483648
}

const PRIME = 998244353

func power(b, e uint64) uint64 {
	result := uint64(1)
	for e > 0 {
		if e&1 == 1 {
			result = result * b % PRIME
		}
		b = b * b % PRIME
		e >>= 1
	}
	return result
}

func transform(a, roots []uint64, root uint64) {
	size := uint64(len(a))
	j := uint64(0)
	for i := uint64(1); i < size; i++ {
		bit := size >> 1
		for j&bit != 0 {
			j ^= bit
			bit >>= 1
		}
		j ^= bit
		if i < j {
			a[i], a[j] = a[j], a[i]
		}
	}
	for width := uint64(1); width < size; width *= 2 {
		step := power(root, size/(width*2))
		roots[0] = 1
		for i := uint64(1); i < width; i++ {
			roots[i] = roots[i-1] * step % PRIME
		}
		for start := uint64(0); start < size; start += width * 2 {
			low := a[start : start+width]
			high := a[start+width:][:len(low)]
			r := roots[:len(low)]
			for i, x := range low {
				y := high[i] * r[i] % PRIME
				if x+y >= PRIME {
					low[i] = x + y - PRIME
				} else {
					low[i] = x + y
				}
				if x >= y {
					high[i] = x - y
				} else {
					high[i] = x + PRIME - y
				}
			}
		}
	}
}

func solve(n uint64) uint64 {
	size := uint64(1) << n
	a := make([]uint64, size)
	roots := make([]uint64, size)
	seed := uint64(42)
	for i := range a[:size/2] {
		seed = next(seed)
		a[i] = seed % PRIME
	}
	root := power(3, (PRIME-1)/size)
	transform(a, roots, root)
	for i, x := range a {
		a[i] = x * x % PRIME
	}
	transform(a, roots, power(root, PRIME-2))
	h := uint64(0)
	for _, x := range a {
		h = (h*31 + x) % 1000000007
	}
	return h
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
