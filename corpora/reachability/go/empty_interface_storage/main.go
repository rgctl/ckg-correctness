package main

import "fmt"

var slot any

func Store(value any) { slot = value }

func Invoke() {
	Store(Handler) // @call store
	if f, ok := slot.(func()); ok {
		f() // @call invoke
	}
}

func Handler() { fmt.Println("Handler") }

func main() { Invoke() }
