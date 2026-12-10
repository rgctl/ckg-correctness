package main

import "fmt"

type I interface{ M((int)) }
type W struct{}

func (W) M(int)  { fmt.Println("W.M") }
func Invoke(i I) { i.M(4) }
func main()      { Invoke(W{}) }
