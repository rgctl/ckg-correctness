package main

import "fmt"

type I[T any] interface{ M(T) }
type W struct{}

func (W) M(int)       { fmt.Println("W.M") }
func Invoke(i I[int]) { i.M(0) }
func main()           { Invoke(W{}) }
