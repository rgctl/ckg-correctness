package main

import "fmt"

type W struct{}
type Alias = W
type I interface{ M() }

func (Alias) M() { fmt.Println("W.M") }
func Invoke(i I) { i.M() }
func main()      { Invoke(W{}) }
