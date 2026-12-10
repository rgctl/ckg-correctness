//go:build !cgo

package main

import "fmt"

func (R) M() { fmt.Println("R.M") }
