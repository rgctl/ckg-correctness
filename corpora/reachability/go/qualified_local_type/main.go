package main

import (
	"fmt"
	"proof/fixture/api"
)

type Writer struct{}

func (Writer) Save(api.Token) { fmt.Println("Writer.Save") }

var _ api.Store = Writer{}

func Invoke(s api.Store) { s.Save(api.Token{}) }
func main()              { Invoke(Writer{}) }
