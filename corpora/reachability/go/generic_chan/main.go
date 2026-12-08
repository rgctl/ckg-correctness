package main

import "fmt"

type I interface{ M(chan int) }
type W[T any] struct{}

func (W[T]) M(chan T) { fmt.Println("W.M") }
func Invoke(i I)      { i.M(nil) }
func main()           { Invoke(W[int]{}) }
