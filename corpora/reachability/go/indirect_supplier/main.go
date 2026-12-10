package main

import "fmt"

func A() {}
func B() { fmt.Println("B") }
func Invoke(f func()) {
	f() // @call invoke_f
}
func main() {
	Invoke(A)
	via := Invoke
	via(B)
}
