package main

import "fmt"

func A() {}
func B() { fmt.Println("B") }
func Launch(f func()) {
	defer f() // @call defer_f
}
func main() {
	Launch(A)
	via := Launch
	via(B)
}
