package main

import "fmt"

type I interface{ M(Token) }
type W struct{}
type V struct{}

func (W) M(int)           { fmt.Println("W.M") }
func (V) M(string)        { fmt.Println("V.M") }
func Invoke(i I, t Token) { i.M(t) }
