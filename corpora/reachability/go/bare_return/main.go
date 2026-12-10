package main

import "fmt"

func A() {}
func B() { fmt.Println("B") }
func choose(flag bool) (f func()) {
	if flag {
		return A
	}
	f = B
	return
}
func Invoke() {
	f := choose(false)
	f() // @call invoke_f
}
func main() { Invoke() }
