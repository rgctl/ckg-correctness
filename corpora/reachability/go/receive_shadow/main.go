package main

import "fmt"

func Outer() { fmt.Println("Outer") }
func Inner() { fmt.Println("Inner") }

func InsideCase() {
	f := Outer
	ch := make(chan func(), 1)
	ch <- Inner
	select {
	case f := <-ch:
		f() // @call inside_case
	default:
	}
	_ = f
}

func OutsideCase() {
	f := Outer
	ch := make(chan func(), 1)
	ch <- Inner
	select {
	case f := <-ch:
		_ = f
	default:
	}
	f() // @call outside_case
}

func Combined() {
	f := Outer
	ch := make(chan func(), 1)
	ch <- Inner
	select {
	case f := <-ch:
		f() // @call combined_inner
	default:
	}
	f() // @call combined_outer
}

func main() {
	InsideCase()
	OutsideCase()
	Combined()
}
