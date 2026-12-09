package main

import "fmt"

type I interface {
	M()
	Tag()
	N()
}
type A struct{}

func (B) N()     { fmt.Println("B.N") }
func (A) M()     { fmt.Println("A.M") }
func Invoke(i I) { i.M(); i.N() }
func main()      { Invoke(W{}) }
