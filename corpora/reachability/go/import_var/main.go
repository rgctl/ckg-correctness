package main

import "proof/fixture/shared"

func Invoke() {
	shared.F() // @call shared_f
}
func main() { Invoke() }
