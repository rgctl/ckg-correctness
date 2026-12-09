package main

import "fmt"

type Empty interface{}
type I interface{ Empty }
type W struct{}

func (W) M()     { fmt.Println("W.M") }
func Invoke(i I) { i.(W).M() }
func main()      { Invoke(W{}) }
