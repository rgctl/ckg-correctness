package main

import "fmt"

type I interface{}
type W struct{}

func (W) M()     { fmt.Println("W.M") }
func Invoke(i I) { i.(W).M() }
func main()      { Invoke(W{}) }
