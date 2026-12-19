package main

import "fmt"

func checksum(table []uint64, data []byte, size uint64, seed uint64) uint64 {
	crc := seed
	i := uint64(0)
	for i < size {
		crc = table[(crc^uint64(data[i]))&255] ^ (crc >> 8)
		i++
	}
	return crc
}

func solve(n uint64) uint64 {
	table := make([]uint64, 256)
	i := uint64(0)
	for i < 256 {
		value := i
		bit := uint64(0)
		for bit < 8 {
			if (value & 1) == 1 {
				value = (value >> 1) ^ 3988292384
			} else {
				value = value >> 1
			}
			bit++
		}
		table[i] = value
		i++
	}
	size := uint64(1048576)
	data := make([]byte, size)
	seed := uint64(42)
	i = 0
	for i < size {
		seed = (seed*1103515245 + 12345) % 2147483648
		data[i] = byte((seed >> 16) & 255)
		i++
	}
	crc := uint64(4294967295)
	rounds := uint64(0)
	for rounds < n {
		crc = checksum(table, data, size, crc)
		rounds++
	}
	return crc
}
func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
