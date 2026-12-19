package main

import "fmt"

func hash_bytes(data []byte, size uint64, seed uint64) uint64 {
	h := seed
	i := uint64(0)
	for i < size {
		h = (h ^ uint64(data[i])) * 1099511628211
		i++
	}
	return h
}

func solve(n uint64) uint64 {
	size := uint64(1048576)
	data := make([]byte, size)
	seed := uint64(42)
	i := uint64(0)
	for i < size {
		seed = (seed*1103515245 + 12345) % 2147483648
		data[i] = byte((seed >> 16) & 255)
		i++
	}
	h := uint64(1469598103934665603)
	rounds := uint64(0)
	for rounds < n {
		h = hash_bytes(data, size, h)
		rounds++
	}
	return h >> 1
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
