package main

import "fmt"

func Sequence(yield func(int) bool) {
	f := func() { yield(1) }
	f()
}
func Visit() { fmt.Println("Visit") }
func Invoke() {
	for range Sequence {
		Visit()
	}
}
func main() { Invoke() }
