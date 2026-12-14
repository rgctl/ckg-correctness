package main

import "fmt"

var boxedAny any
var boxedInterface interface{}

func StoreAny(v any)               { boxedAny = v }
func StoreInterface(v interface{}) { boxedInterface = v }

func SupplyOnly() {
	StoreAny(AnyHandler)             // @call store_any
	StoreInterface(InterfaceHandler) // @call store_interface
}

func InvokeAny(v any) {
	if f, ok := v.(func()); ok {
		f() // @call invoke_any
	}
}

func InvokeInterface(v interface{}) {
	if f, ok := v.(func()); ok {
		f() // @call invoke_interface
	}
}

func AnyHandler()       { fmt.Println("AnyHandler") }
func InterfaceHandler() { fmt.Println("InterfaceHandler") }

func main() {
	SupplyOnly()
	InvokeAny(AnyHandler)
	InvokeInterface(InterfaceHandler)
}
