package main

import "fmt"

func helper() { fmt.Println("helper") }

func Shadowed(callback func()) {
	if helper := callback; helper != nil {
		helper() // @call shadowed_helper
	}
}

func Identity[T any](value T) T {
	fmt.Println("Identity")
	return value
}

func Indexed(Identity []func(int) int) int {
	return Identity[0](1) // @call indexed_lit
}

func IndexedIdentifier(Identity []func(int) int, int int) int {
	return Identity[int](1) // @call indexed_ident
}

func main() {
	Shadowed(helper)
	_ = Indexed([]func(int) int{Identity[int]})
	_ = IndexedIdentifier([]func(int) int{Identity[int]}, 0)
}
