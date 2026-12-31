package main

import "fmt"

func flips_of(p []uint64) uint64 {
	flips := uint64(0)
	for p[0] != 0 {
		for low, high := uint64(0), p[0]; low < high; low, high = low+1, high-1 {
			p[low], p[high] = p[high], p[low]
		}
		flips++
	}
	return flips
}

func solve(n uint64) uint64 {
	now := make([]uint64, n)
	turned := make([]uint64, n)
	count := make([]uint64, n)
	for i := range now {
		now[i] = uint64(i)
	}
	total, most := uint64(0), uint64(0)
	r := n
	for {
		for r > 1 {
			count[r-1] = r
			r--
		}
		copy(turned, now)
		flips := flips_of(turned)
		total += flips
		most = max(most, flips)
		for {
			if r == n {
				return total*1000 + most
			}
			first := now[0]
			copy(now[:r], now[1:r+1])
			now[r] = first
			count[r]--
			if count[r] > 0 {
				break
			}
			r++
		}
	}
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
