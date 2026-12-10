package main

import "fmt"

func B(...int)                 { fmt.Println("B") }
func Invoke(f func(...int))    { f(1, 2, 3) }
func main() {
	m := map[int]func(...int){0: B}
	Invoke(m[0])
}
