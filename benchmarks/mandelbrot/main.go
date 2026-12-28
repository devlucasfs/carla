package main

import "fmt"

// Two points of a row at a time: one that left keeps its count
func escape(ca float64, cb float64, cy float64) uint64 {
	var xa, ya, xb, yb float64
	a, b, count := true, true, uint64(0)
	for i := 0; i < 200; i++ {
		aa, bb, cc, dd := xa*xa, ya*ya, xb*xb, yb*yb
		if aa+bb > 4 {
			a = false
		}
		if cc+dd > 4 {
			b = false
		}
		if a {
			count++
		}
		if b {
			count++
		}
		if !a && !b {
			break
		}
		ya = 2*xa*ya + cy
		xa = aa - bb + ca
		yb = 2*xb*yb + cy
		xb = cc - dd + cb
	}
	return count
}

func alone(cx float64, cy float64) uint64 {
	var x, y float64
	for count := uint64(0); count < 200; count++ {
		xx, yy := x*x, y*y
		if xx+yy > 4 {
			return count
		}
		y = 2*x*y + cy
		x = xx - yy + cx
	}
	return 200
}

func solve(n uint64) uint64 {
	size, total := float64(n), uint64(0)
	place := func(col uint64) float64 { return float64(col)*3/size - 2 }
	for row := uint64(0); row < n; row++ {
		cy := float64(row)*2/size - 1
		col := uint64(0)
		for ; col+2 <= n; col += 2 {
			total += escape(place(col), place(col+1), cy)
		}
		for ; col < n; col++ {
			total += alone(place(col), cy)
		}
	}
	return total
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
