package main

import "fmt"

func First() int  { fmt.Println("First"); return 1 }
func Second() int { fmt.Println("Second"); return 2 }

var _ = First()
var _ = Second()

func init() { Second() }
func init() { Second() }
func main() {}
