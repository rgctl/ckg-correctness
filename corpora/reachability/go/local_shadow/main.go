package main

import "fmt"

type I interface {
	M()
	N()
}
type A struct{}

func (A) M() { fmt.Println("A.M") }

type B struct{}

func (B) N() {}

type W struct{ A }

func Invoke() {
	type W struct {
		A
		B
	}
	var v I = W{}
	v.M()
}

func main() { Invoke() }
