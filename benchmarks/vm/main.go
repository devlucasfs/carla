package main

import "fmt"

type Code struct{ op, a, b, to uint64 }

func execute(code []Code, r []uint64) uint64 {
	at := uint64(0)
	for {
		now := &code[at]
		a, b := now.a, now.b
		at++
		switch now.op {
		case 0:
			return r[a]
		case 1:
			r[a] = r[b]
		case 2:
			r[a] += r[b]
		case 3:
			r[a] *= r[b]
		case 4:
			r[a] ^= r[b]
		case 5:
			r[a] >>= r[b] & 63
		default:
			if r[a] < r[b] {
				at = now.to
			}
		}
	}
}

func solve(n uint64) uint64 {
	code := []Code{{3, 2, 4, 0}, {2, 2, 0, 0}, {1, 5, 2, 0}, {5, 5, 6, 0}, {4, 2, 5, 0}, {2, 0, 3, 0}, {6, 0, 1, 0}, {0, 2, 0, 0}}
	r := []uint64{0, n, 0, 1, 31, 0, 13, 0}
	return execute(code, r)
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
