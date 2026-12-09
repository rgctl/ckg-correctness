package main

import "fmt"

func A()            {}
func B()            { fmt.Println("B") }
func set(p *func()) { *p = B }
func Invoke() {
	f := A
	set(&f)
	f() // @call invoke_f
}
func main() { Invoke() }
