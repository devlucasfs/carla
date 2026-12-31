package main

import "fmt"

func next(seed uint64) uint64 {
	return (seed*1103515245 + 12345) % 2147483648
}

func solve(n uint64) uint64 {
	width := n + 2
	far := make([]uint32, width*width)
	queue := make([]uint32, width*width)
	seed := uint64(42)
	for y := uint64(1); y <= n; y++ {
		for x := uint64(1); x <= n; x++ {
			seed = next(seed)
			if (seed>>16)%5 != 0 {
				far[y*width+x] = 1
			}
		}
	}
	start := width + 1
	far[start] = 2
	queue[0] = uint32(start)
	head, tail := uint64(0), uint64(1)
	total := uint64(0)
	for head < tail {
		at := uint64(queue[head])
		head++
		away := far[at]
		total += uint64(away) - 2
		for _, to := range [4]uint64{at - width, at - 1, at + 1, at + width} {
			if far[to] == 1 {
				far[to] = away + 1
				queue[tail] = uint32(to)
				tail++
			}
		}
	}
	return total*10 + tail%10
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
