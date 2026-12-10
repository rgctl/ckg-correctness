package main

type Contract interface {
	M()
	Mark()
}
type W struct {
	L
	R
}
type L struct{}
type R struct{}

func (W) Mark() {}

var _ Contract = W{}

func Invoke(s Contract) { s.M() }
func main()             { Invoke(W{}) }
