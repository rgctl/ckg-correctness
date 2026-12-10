package main

import "fmt"

type I interface{ M([1 + 1]byte) }
type W struct{}

func (W) M([2]byte) { fmt.Println("W.M") }
func Invoke(i I)    { i.M([2]byte{}) }
func main()         { Invoke(W{}) }
