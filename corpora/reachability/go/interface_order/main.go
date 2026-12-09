package main

import "fmt"

type I interface {
	M(interface {
		Read()
		Close()
	})
}
type W struct{}

func (W) M(interface {
	Close()
	Read()
})               { fmt.Println("W.M") }
func Invoke(i I) { i.M(nil) }
func main()      { Invoke(W{}) }
