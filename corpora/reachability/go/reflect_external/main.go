package main

import (
	"fmt"
	"reflect"
)

func Target()                                            { fmt.Println("Target") }
func Invoke(call func([]reflect.Value) []reflect.Value)  { call(nil) }
