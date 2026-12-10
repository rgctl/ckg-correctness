package main

import "fmt"

func A() {}
func B() { fmt.Println("B") }
func Invoke() {
	f := A
	ch := make(chan func(), 1)
	ch <- B
	select {
	case f = <-ch:
	default:
	}
	f() // @call invoke_f
}
func main() { Invoke() }
