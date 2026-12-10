package main

import "fmt"

type I interface{ M(any, byte, rune) }
type W struct{}

func (W) M(interface{}, uint8, int32) { fmt.Println("W.M") }
func Invoke(i I)                      { i.M(nil, 0, 0) }
func main()                           { Invoke(W{}) }
