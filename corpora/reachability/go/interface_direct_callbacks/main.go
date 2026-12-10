package main

import "fmt"

type I interface{ apply(func()) }
type W struct{}

func (W) apply(f func()) {
	f() // @call apply_f
}
func A()           { fmt.Println("A") }
func B()           { fmt.Println("B") }
func direct(w W)   { w.apply(A) }
func indirect(i I) { i.apply(B) }
func main() {
	direct(W{})
	indirect(W{})
}
