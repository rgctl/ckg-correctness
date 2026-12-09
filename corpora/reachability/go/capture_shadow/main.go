package main

import "fmt"

func A()    {}
func B()    { fmt.Println("B") }
func Pick() {}
func Invoke() {
	Pick := B
	f := func() {
		Pick() // @call invoke_pick
	}
	f()
}
func main() { Invoke() }
