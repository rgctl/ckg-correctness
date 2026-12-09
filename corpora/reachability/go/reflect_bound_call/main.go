package main

import (
	"fmt"
	"reflect"
)

func B() { fmt.Println("B") }
func Invoke(r reflect.Value) {
	dispatch := r.Call
	dispatch(nil) // @call dispatch_call
}
func main() { Invoke(reflect.ValueOf(B)) }
