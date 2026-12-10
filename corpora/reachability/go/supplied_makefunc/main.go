package main

import (
	"fmt"
	"reflect"
)

type Maker func(reflect.Type, func([]reflect.Value) []reflect.Value) reflect.Value

func Bridge([]reflect.Value) []reflect.Value { fmt.Println("Bridge"); return nil }
func Build(mk Maker) func(int, int, int) {
	var f func(int, int, int)
	return mk(reflect.TypeOf(f), Bridge).Interface().(func(int, int, int))
}
func Invoke(f func(int, int, int)) {
	f(1, 2, 3) // @call invoke_f
}
func main() { Invoke(Build(reflect.MakeFunc)) }
