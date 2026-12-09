//go:build !alpha

package main

import "fmt"

func (Right) M() { fmt.Println("Right.M") }
