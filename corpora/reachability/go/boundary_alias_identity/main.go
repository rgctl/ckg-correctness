package main

import "fmt"

type I interface{ M(Token) }
type W struct{}

func (W) M(int)  { fmt.Println("W.M") }
func Invoke(i I) { i.M(3) }
func main()      { Invoke(W{}) }
