package main

import (
	"fmt"
	b "proof/fixture/shared"
)

type W struct{}

func (W) M(b.T) { fmt.Println("W.M") }
