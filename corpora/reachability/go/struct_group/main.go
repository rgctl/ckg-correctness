package main

import "fmt"

type I interface{ M(struct{ A, B int }) }
type W struct{}

func (W) M(struct {
	A int
	B int
})               { fmt.Println("W.M") }
func Invoke(i I) { i.M(struct{ A, B int }{}) }
func main()      { Invoke(W{}) }
