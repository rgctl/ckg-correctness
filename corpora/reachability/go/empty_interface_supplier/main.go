package main

import "fmt"

func InvokeAny() {
	v := SupplyAny()
	if f, ok := v.(func()); ok {
		f() // @call invoke_any
	}
}

func InvokeInterface() {
	v := SupplyInterface()
	if f, ok := v.(func()); ok {
		f() // @call invoke_interface
	}
}

func AnyHandler()       { fmt.Println("AnyHandler") }
func InterfaceHandler() { fmt.Println("InterfaceHandler") }

func main() {
	InvokeAny()       // @call start_any
	InvokeInterface() // @call start_interface
}
