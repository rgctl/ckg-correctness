package main

import "fmt"

var callback = B
var Trigger = callback() // @call init_cb

func B() int { fmt.Println("B"); return 1 }
func main()  { _ = Trigger }
