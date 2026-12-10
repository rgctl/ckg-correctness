package main

import "fmt"

type A struct{}
type B struct{}

func (A) M() { fmt.Println("A.M") }
func (B) N() {}

type I interface {
	M()
	N()
}

func Invoke(i I) { i.M() }

func main() {
	Invoke(struct {
		A
		B
	}{})
}
