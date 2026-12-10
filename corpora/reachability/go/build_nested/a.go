//go:build alpha

package main

import "fmt"

type X = int
type A = []X

func (W) M([]int, map[string]int) { fmt.Println("W.M") }
