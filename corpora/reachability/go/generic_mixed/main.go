package main

import "fmt"

type I interface{ M(func(int, int)) }
type W[T any] struct{}

func (W[T]) M(func(T, int)) { fmt.Println("W.M") }
func Invoke(i I)            { i.M(nil) }
func main()                 { Invoke(W[int]{}) }
