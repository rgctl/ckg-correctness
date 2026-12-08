package main

import "fmt"

type W struct{}

func (W) init() { fmt.Println("W.init") }

var methods = []func(){W{}.init}

func Invoke() { methods[0]() }
func main()   { Invoke() }
