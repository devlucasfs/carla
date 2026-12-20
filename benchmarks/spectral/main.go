package main

import "fmt"

func cell(i, j uint64) float64 {
	return 1 / float64((i+j)*(i+j+1)/2+i+1)
}

func times(v, out []float64) {
	for i := range out {
		var sum float64
		for j := range v {
			sum += cell(uint64(i), uint64(j)) * v[j]
		}
		out[i] = sum
	}
}

func timesTransposed(v, out []float64) {
	for i := range out {
		var sum float64
		for j := range v {
			sum += cell(uint64(j), uint64(i)) * v[j]
		}
		out[i] = sum
	}
}

func solve(n uint64) int64 {
	u := make([]float64, n)
	v := make([]float64, n)
	t := make([]float64, n)
	for i := range u {
		u[i] = 1
	}

	for step := 0; step < 10; step++ {
		times(u, t)
		timesTransposed(t, v)
		times(v, t)
		timesTransposed(t, u)
	}

	var uv, vv float64
	for i := range u {
		uv += u[i] * v[i]
		vv += v[i] * v[i]
	}
	return int64(uv / vv * 1e15)
}

func main() {
	var n uint64
	fmt.Scan(&n)
	fmt.Println(solve(n))
}
