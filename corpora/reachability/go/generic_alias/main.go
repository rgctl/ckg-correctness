package main

import "fmt"

type Bucket[T any] = []T
type I interface{ M(Bucket[int]) }
type W struct{}

func (W) M([]int) { fmt.Println("W.M") }
func Invoke(i I)  { i.M(nil) }
func main()       { Invoke(W{}) }
