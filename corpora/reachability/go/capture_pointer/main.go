package main

import "fmt"

func A() {}
func B() { fmt.Println("B") }
func Invoke() {
	f := A
	func() { p := &f; *p = B }()
	f() // @call invoke_f
}
func main() { Invoke() }
