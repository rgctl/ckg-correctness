package main

import "fmt"

func A() {}
func B() { fmt.Println("B") }
func Invoke(f func()) {
	f() // @call invoke_f
}
func Factory() func(func()) { return Invoke }
func main() {
	Invoke(A)
	Factory()(B)
}
