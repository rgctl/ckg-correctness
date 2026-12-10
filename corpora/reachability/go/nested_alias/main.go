package main

import "fmt"

type Twice = []byte
type I interface{ M(Twice) }
type W struct{}

func (W) M([]uint8) { fmt.Println("W.M") }
func Invoke(i I)    { i.M(nil) }
func main()         { Invoke(W{}) }
