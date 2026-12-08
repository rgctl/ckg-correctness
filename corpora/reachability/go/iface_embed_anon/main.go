package main

import "fmt"

type Reader interface{ Read() }
type I interface{ M(interface{ Reader }) }
type W struct{}

func (W) M(interface{ Read() }) { fmt.Println("W.M") }
func Invoke(i I)                { i.M(nil) }
func main()                     { Invoke(W{}) }
