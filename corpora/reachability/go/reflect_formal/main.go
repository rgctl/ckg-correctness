package main

import (
	"fmt"
	"reflect"
)

func B() { fmt.Println("B") }
func Dispatch(call func([]reflect.Value) []reflect.Value) {
	call(nil) // @call invoke_call
}
func main() { Dispatch(reflect.ValueOf(B).Call) }
