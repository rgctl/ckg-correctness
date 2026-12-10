package main

import (
	"fmt"
	"proof/fixture/api"
)

type Arg int
type Distinct interface{ Different(Arg) }
type I interface {
	M(api.Token, api.Bucket[int])
}
type W struct{}

func (W) M(int, []int) { fmt.Println("W.M") }
func Invoke(i I)       { i.M(0, nil) }
func main() {
	Invoke(W{})
	if _, same := any(api.Foreign{}).(Distinct); same {
		panic("api.Foreign must not satisfy main.Distinct")
	}
}
