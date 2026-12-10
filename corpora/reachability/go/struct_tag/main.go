package main

import "fmt"

type I interface {
	M(struct {
		A string `json:"a"`
	})
}
type W struct{}

func (W) M(struct {
	A string "json:\"a\""
}) { fmt.Println("W.M") }
func Invoke(i I) {
	i.M(struct {
		A string `json:"a"`
	}{})
}
func main() { Invoke(W{}) }
