package main

import "fmt"

type I interface{ M(func(a int) (b int)) }
type W struct{}

func (W) M(func(int) int) { fmt.Println("W.M") }
func Invoke(i I)          { i.M(nil) }
func main()               { Invoke(W{}) }
