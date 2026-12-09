package main

import "fmt"

func Save()  { fmt.Println("Save") }
func Load()  { fmt.Println("Load") }
func Clear() {}
func Invoke(f func()) {
	f() // @call invoke_f
}
func One() { Invoke(Save) }
func Two() { Invoke(Load) }
func main() {
	One()
	Two()
}
