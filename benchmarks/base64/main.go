package main

import "fmt"

func next(seed uint64) uint64 {
	return (seed*1103515245 + 12345) % 2147483648
}

func encode(from, to []uint8, letters string) {
	for len(from) >= 3 && len(to) >= 4 {
		bits := uint64(from[0])<<16 | uint64(from[1])<<8 | uint64(from[2])
		to[0] = letters[bits>>18]
		to[1] = letters[bits>>12&63]
		to[2] = letters[bits>>6&63]
		to[3] = letters[bits&63]
		from, to = from[3:], to[4:]
	}
}

func solve(n uint64) uint64 {
	const letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
	from := make([]uint8, 786432)
	to := make([]uint8, len(from)/3*4)
	seed := uint64(42)
	for i := range from {
		seed = next(seed)
		from[i] = uint8(seed >> 16)
	}
	h := uint64(0)
	for turn := range n {
		from[turn] = uint8(turn)
		encode(from, to, letters)
		h = (h*31 + uint64(to[turn*7])) % 1000000007
	}
	for _, x := range to {
		h = (h*31 + uint64(x)) % 1000000007
	}
	return h
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
