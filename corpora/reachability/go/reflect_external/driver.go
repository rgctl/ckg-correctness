package main

import "reflect"

func main() { Invoke(reflect.ValueOf(Target).Call) }
