package main

import (
	"fmt"
	. "reflect"
)

func Bridge([]Value) []Value { fmt.Println("Bridge"); return nil }
func Invoke(f func(int, int, int)) {
	f(1, 2, 3) // @call invoke_f
}
func main() {
	var f func(int, int, int)
	mk := MakeFunc
	f = mk(TypeOf(f), Bridge).Interface().(func(int, int, int))
	Invoke(f)
}
