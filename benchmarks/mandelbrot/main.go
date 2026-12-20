package main

import "fmt"

func escape(cx, cy float64) uint64 {
	var x, y float64
	for count := uint64(0); count < 200; count++ {
		xx := x * x
		yy := y * y
		if xx+yy > 4 {
			return count
		}
		y = 2*x*y + cy
		x = xx - yy + cx
	}
	return 200
}

func solve(n uint64) uint64 {
	size := float64(n)
	var total uint64
	for row := uint64(0); row < n; row++ {
		cy := float64(row)*2/size - 1
		for col := uint64(0); col < n; col++ {
			total += escape(float64(col)*3/size-2, cy)
		}
	}
	return total
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
