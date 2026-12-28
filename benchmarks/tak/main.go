package main

import "fmt"

// The last call is a loop, and a call that would only answer isn't made
func ask(x uint64, y uint64, z uint64) uint64 {
	if y >= x {
		return z
	}
	return takeuchi(x, y, z)
}

func takeuchi(x uint64, y uint64, z uint64) uint64 {
	for y < x {
		x, y, z = ask(x-1, y, z), ask(y-1, z, x), ask(z-1, x, y)
	}
	return z
}

func solve(n uint64) uint64 {
	return takeuchi(n*3+50, n*2+50, n+50)
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
