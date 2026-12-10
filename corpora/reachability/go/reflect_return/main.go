package main

import (
	"fmt"
	"reflect"
)

func B() { fmt.Println("B") }
func method(r reflect.Value) func([]reflect.Value) []reflect.Value {
	return r.Call
}
func Dispatch() {
	call := method(reflect.ValueOf(B))
	call(nil) // @call invoke_call
}
func main() { Dispatch() }
