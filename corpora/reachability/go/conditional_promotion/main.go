package main

import "fmt"

type I interface {
	M()
	Mark()
}
type DeepBody struct{}

func (DeepBody) M() { fmt.Println("DeepBody.M") }

type Deep struct{ DeepBody }
type Shallow struct{}
type W struct {
	Shallow
	Deep
}

func (W) Mark() {}

var _ I = W{}

func Invoke(v I) { v.M() }
func main()      { Invoke(W{}) }
