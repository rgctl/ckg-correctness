package main

import "fmt"

func A()                     { fmt.Println("A") }
func B()                     { fmt.Println("B") }
func Apply(i int, f func())  { f() }
func Pair() (int, func())    { return 0, B }
func Supply()                { Apply(0, A) }
func Invoke()                { Apply(Pair()) }
func main()                  { Supply(); Invoke() }
