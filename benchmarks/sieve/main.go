package main

import "fmt"

const block = 1 << 18

// The same marks, a part of the array at a time, so that it's in the cache
func solve(n uint64) uint64 {
	composite := make([]bool, n+1)
	var primes, following []uint64 // and what each of them marks next
	for i := uint64(2); i*i <= n; i++ {
		if !composite[i] {
			for j := i * i; j*j <= n; j += i {
				composite[j] = true
			}
			primes = append(primes, i)
			following = append(following, i*i)
		}
	}
	for start := uint64(0); start <= n; start += block {
		part := composite[:min(start+block, n+1)]
		for k, p := range primes {
			j := following[k]
			for ; j < uint64(len(part)); j += p {
				part[j] = true
			}
			following[k] = j
		}
	}
	count := uint64(0)
	for i := uint64(2); i <= n; i++ {
		if !composite[i] {
			count++
		}
	}
	return count
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
