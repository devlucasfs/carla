package main

import "fmt"

func next(seed uint64) uint64 {
	return (seed*1103515245 + 12345) % 2147483648
}

func squeeze(text []uint8, last *[65536]uint32) uint64 {
	h := uint64(0)
	i, size := uint64(0), uint64(len(text))
	for i+4 <= size {
		b := text[i : i+4]
		four := uint64(b[0]) | uint64(b[1])<<8 | uint64(b[2])<<16 | uint64(b[3])<<24
		slot := four * 2654435761 >> 16 & 65535
		before := uint64(last[slot])
		last[slot] = uint32(i + 1)
		length := uint64(0)
		if before > 0 {
			start := before - 1
			for i+length < size && text[start+length] == text[i+length] {
				length++
			}
		}
		if length >= 4 {
			h = (h*31 + length*65536 + i - before) % 1000000007
			i += length
		} else {
			h = (h*31 + uint64(text[i])) % 1000000007
			i++
		}
	}
	return h
}

func solve(n uint64) uint64 {
	const size = 1048576
	text := make([]uint8, 0, size+9)
	seed := uint64(42)
	for len(text) < size {
		seed = next(seed)
		word := seed >> 16 & 255
		for k := range 3 + word%6 {
			text = append(text, uint8(97+(word*7+k*k*5)%26))
		}
		text = append(text, 32)
	}
	text = text[:size]
	var last [65536]uint32
	total := uint64(0)
	for turn := range n {
		text[turn*100] = 33
		clear(last[:])
		total += squeeze(text, &last)
	}
	return total
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
