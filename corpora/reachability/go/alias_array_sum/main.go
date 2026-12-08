package main

import "fmt"

type Alias = [1 + 1]int
type I interface{ M(Alias) }
type W struct{}

func (W) M([1 + 1]int) { fmt.Println("W.M") }
func Invoke(i I)       { var zero Alias; i.M(zero) }
func main()            { Invoke(W{}) }
