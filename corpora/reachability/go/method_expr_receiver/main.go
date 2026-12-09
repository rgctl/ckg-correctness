package main

import "fmt"

type W struct{}

func A() {}
func B() { fmt.Println("B") }
func (w W) Invoke(f func()) {
	f() // @call invoke_f
}
func main() {
	var w W
	w.Invoke(A)
	unbound := W.Invoke
	unbound(w, B)
}
