package main

import (
	"fmt"
	"proof/fixture/foreign"
)

func A()            {}
func F(x int) func() { return A }
func B()            { fmt.Println("B") }

type Box struct{ F func() }
type FactoryBox struct{ F func() func() }

func Factory() func()         { return B }
func Field(a Box) {
	F(1)
	a.F() // @call field_call
}
func Qualified() {
	F(1)
	foreign.F() // @call qualified_call
}
func Result(a FactoryBox) {
	F(1)
	f := a.F()
	f() // @call result_call
}
func main() {
	foreign.F = B
	Field(Box{B})
	Qualified()
	Result(FactoryBox{Factory})
}
