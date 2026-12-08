package main

import "fmt"

type W struct{}

func A()                  { fmt.Println("A") }
func B()                  { fmt.Println("B") }
func C()                  { fmt.Println("C") }
func (W) Run(f func())    { f() }
func Supply()             { W{}.Run(A) }
func Invoke()             { W := W{}; g := W.Run; g(B) }
func Expression()         { x := (*W).Run; x(&W{}, C) }
func main()               { Supply(); Invoke(); Expression() }
