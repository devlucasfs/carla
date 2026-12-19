package main

import "fmt"

func count_matches(text []byte, size uint64, pattern []byte, length uint64) uint64 {
	count := uint64(0)
	i := uint64(0)
	for i+length <= size {
		j := uint64(0)
		for j < length && uint64(text[i+j]) == uint64(pattern[j]) {
			j++
		}
		if j == length {
			count++
		}
		i++
	}
	return count
}

func solve(n uint64) uint64 {
	size := uint64(1048576)
	text := make([]byte, size)
	seed := uint64(42)
	i := uint64(0)
	for i < size {
		seed = (seed*1103515245 + 12345) % 2147483648
		text[i] = byte(((seed >> 16) & 1) + 97)
		i++
	}
	length := uint64(12)
	pattern := make([]byte, length)
	total := uint64(0)
	rounds := uint64(0)
	for rounds < n {
		i = 0
		for i < length {
			pattern[i] = byte(uint64(text[rounds*1000+i]))
			i++
		}
		total += count_matches(text, size, pattern, length)
		rounds++
	}
	return total
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
