package main

import (
	"fmt"
	"proof/fixture/foreign"
)

func B()    { fmt.Println("B") }
func init() { foreign.F = B }
func Invoke() {
	foreign.F() // @call foreign_f
}
func main() { Invoke() }
