package main

import "fmt"

func A() {}
func B() { fmt.Println("B") }
func factory() (f func()) {
	defer func() { f = B }()
	return A
}
func Invoke() {
	f := factory()
	f() // @call invoke_f
}
func main() { Invoke() }
