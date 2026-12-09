package main

import "fmt"

func A()        {}
func B()        { fmt.Println("B") }
func Internal() { Invoke(A) }
func Invoke(f func()) {
	f() // @call invoke_f
}
