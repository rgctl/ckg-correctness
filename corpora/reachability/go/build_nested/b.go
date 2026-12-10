//go:build !alpha

package main

import "fmt"

type X = string
type A = []X

func (W) M([]string, []int) { fmt.Println("W.M") }
