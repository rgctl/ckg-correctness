package main

import "fmt"

func Noop()   {}
func Target() { fmt.Println("Target") }

func Invoke() {
	var cb func()
	set := func() { cb = Target }
	cb = Noop
	set()
	cb() // @call invoke_cb
}

func main() { Invoke() }
