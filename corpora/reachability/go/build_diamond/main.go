package main

import "fmt"

type I interface {
	M()
	N()
	P()
	Tag()
}
type Leaf struct{}
type A struct{}
type B struct{ Deep }
type Deep struct{}

func (A) N()    { fmt.Println("A.N") }
func (A) P()    { fmt.Println("A.P") }
func (B) N()    { fmt.Println("B.N") }
func (Deep) P() { fmt.Println("Deep.P") }
func (Leaf) M() { fmt.Println("Leaf.M") }

type W struct {
	Left
	Right
}

func (W) Tag()   {}
func Invoke(i I) { i.M(); i.N(); i.P() }
func main()      { Invoke(W{}) }
