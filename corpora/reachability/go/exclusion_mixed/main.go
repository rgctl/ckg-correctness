package main

import "fmt"

func Entry()        { Leaf() }
func Leaf()         { fmt.Println("Leaf") }
func Other()        {}
func Open(f func()) { f() } // @call open_cb
func Supply()       { Open(Leaf) }
func main()         { Entry(); Supply() }
