package main

import (
	"fmt"
	"reflect"
)

func Target() { fmt.Println("Target") }
func Invoke() {
	calls := map[string]func([]reflect.Value) []reflect.Value{
		"x": reflect.ValueOf(Target).Call,
	}
	calls["x"](nil)
}
func main() { Invoke() }
