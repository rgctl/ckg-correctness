// Independent fixture oracle: all interface satisfaction comes from go/types.
package main

import (
	"encoding/json"
	"fmt"
	"go/ast"
	"go/build"
	"go/importer"
	"go/parser"
	"go/token"
	"go/types"
	"os"
	"path/filepath"
	"runtime"
	"sort"
	"strings"
)

type Candidate struct {
	Receiver  string    `json:"receiver"`
	Concrete  string    `json:"concrete"`
	Interface string    `json:"interface"`
	Contract  string    `json:"contract"`
	Selection Selection `json:"selection"`
}

// A delegated contract may select several bodies, including through another wrapper.
type Selection struct {
	Kind string `json:"kind"`
	Name string `json:"name"`
}

type Body struct {
	Name        string `json:"name"`
	File        string `json:"file"`
	Start       int    `json:"start"`
	End         int    `json:"end"`
	Line        int    `json:"line"`
	Initializer bool   `json:"initializer,omitempty"`
	Literal     bool   `json:"literal,omitempty"`
}

type CallSite struct {
	ID     string `json:"id"`
	Caller string `json:"caller"`
	File   string `json:"file"`
	Start  int    `json:"start"`
	Line   int    `json:"line"`
}

type Declaration struct {
	File   string `json:"file"`
	Offset int    `json:"offset"`
}

type Result struct {
	Declarations map[string]Declaration `json:"declarations"`
	Bodies       []Body                 `json:"bodies"`
	CallSites    []CallSite             `json:"call_sites,omitempty"`
	Toolchain    string                 `json:"toolchain"`
	Files        []string               `json:"files"`
	Candidates   []Candidate            `json:"candidates"`
}

const defaultModulePath = "proof/fixture"

func readModulePath(dir string) string {
	data, err := os.ReadFile(filepath.Join(dir, "go.mod"))
	if err != nil {
		return defaultModulePath
	}
	for _, line := range strings.Split(string(data), "\n") {
		fields := strings.Fields(strings.TrimSpace(line))
		if len(fields) >= 2 && fields[0] == "module" {
			return fields[1]
		}
	}
	return defaultModulePath
}

func prefix(modulePath string, pkg *types.Package) string {
	if pkg.Path() == modulePath {
		return ""
	}
	return strings.TrimPrefix(pkg.Path(), modulePath+"/") + "."
}

func methodName(modulePath string, fn *types.Func) string {
	fn = fn.Origin()
	sig := fn.Type().(*types.Signature)
	if sig.Recv() == nil {
		return prefix(modulePath, fn.Pkg()) + fn.Name()
	}
	typ := types.Unalias(sig.Recv().Type())
	if ptr, ok := typ.(*types.Pointer); ok {
		typ = types.Unalias(ptr.Elem())
	}
	if named, ok := typ.(*types.Named); ok {
		return prefix(modulePath, fn.Pkg()) + named.Obj().Name() + "." + fn.Name()
	}
	panic("fixture oracle requires a named source receiver")
}

// All but the last method-set index select embedded fields. The final field's
// static type supplies the next contract, including methods inherited by that interface.
func classify(modulePath string, sel *types.Selection, bodies map[*types.Func]bool, packages map[string]*types.Package) (Selection, error) {
	typ := sel.Recv()
	indices := sel.Index()
	for _, index := range indices[:len(indices)-1] {
		if ptr, ok := types.Unalias(typ).(*types.Pointer); ok {
			typ = ptr.Elem()
		}
		typ = typ.Underlying().(*types.Struct).Field(index).Type()
	}
	method := sel.Obj().(*types.Func)
	if types.IsInterface(typ) {
		field, ok := types.Unalias(typ).(*types.Named)
		if !ok || field.Obj().Pkg() == nil || packages[field.Obj().Pkg().Path()] != field.Obj().Pkg() || field.TypeArgs().Len() != 0 || field.Obj().Pkg().Scope().Lookup(field.Obj().Name()) != field.Obj() {
			return Selection{}, fmt.Errorf("embedded interface outside fixture inventory: %v", typ)
		}
		return Selection{"delegate", prefix(modulePath, field.Obj().Pkg()) + field.Obj().Name() + "." + method.Name()}, nil
	}
	if !bodies[method.Origin()] {
		return Selection{}, fmt.Errorf("no fixture source body for %v", method)
	}
	return Selection{"body", methodName(modulePath, method)}, nil
}

// Local imports are type-checked from the same source files passed to graph construction.
// Share package objects so unexported method identity includes the declaring package.
type loader struct {
	root       string
	modulePath string
	build      build.Context
	fset       *token.FileSet
	fallback   types.Importer
	packages   map[string]*types.Package
	instances  map[*ast.Ident]types.Instance
	bodies     map[*types.Func]bool
	result     Result
}

func (l *loader) Import(path string) (*types.Package, error) {
	if path == "C" {
		return types.NewPackage("C", "C"), nil
	}
	if path != l.modulePath && !strings.HasPrefix(path, l.modulePath+"/") {
		return l.fallback.Import(path)
	}
	if pkg := l.packages[path]; pkg != nil {
		return pkg, nil
	}
	rel := strings.TrimPrefix(strings.TrimPrefix(path, l.modulePath), "/")
	dir := filepath.Join(l.root, rel)
	pkg, err := l.build.ImportDir(dir, 0)
	if err != nil {
		return nil, err
	}
	var syntax []*ast.File
	admittedFiles := append(append([]string{}, pkg.GoFiles...), pkg.CgoFiles...)
	sort.Strings(admittedFiles)
	for _, name := range admittedFiles {
		file := filepath.ToSlash(filepath.Join(rel, name))
		data, err := os.ReadFile(filepath.Join(dir, name))
		if err != nil {
			return nil, err
		}
		tree, err := parser.ParseFile(l.fset, file, data, parser.ParseComments)
		if err != nil {
			return nil, err
		}
		l.result.Files = append(l.result.Files, file)
		syntax = append(syntax, tree)
	}
	info := types.Info{Defs: make(map[*ast.Ident]types.Object), Instances: l.instances}
	conf := types.Config{Importer: l}
	typed, err := conf.Check(path, l.fset, syntax, &info)
	if err != nil {
		return nil, err
	}
	l.packages[path] = typed
	initCount := 0
	for _, file := range syntax {
		for _, decl := range file.Decls {
			if fn, ok := decl.(*ast.FuncDecl); ok && fn.Recv == nil && fn.Name.Name == "init" {
				initCount++
			}
		}
	}
	initIndex := 0
	blankIndex := 0
	for _, file := range syntax {
		fileAnnotations, err := l.extractCallAnnotations(file)
		if err != nil {
			return nil, err
		}
		matchedLines := make(map[int]bool)
		seenCallerSites := make(map[string]bool)
		for _, decl := range file.Decls {
			switch d := decl.(type) {
			case *ast.FuncDecl:
				if d.Body == nil {
					continue
				}
				fn := info.Defs[d.Name].(*types.Func)
				l.bodies[fn] = true
				name := methodName(l.modulePath, fn)
				if d.Recv == nil && d.Name.Name == "init" && initCount > 1 {
					initIndex++
					name = fmt.Sprintf("%s#%d", name, initIndex)
				}
				l.record(name, d.Pos(), d.End(), false, false)
				if err := l.recordCallSites(name, d.Body, fileAnnotations, matchedLines, seenCallerSites); err != nil {
					return nil, err
				}
				if err := l.literals(name, d.Body, fileAnnotations, matchedLines, seenCallerSites); err != nil {
					return nil, err
				}
			case *ast.GenDecl:
				if d.Tok == token.TYPE {
					for _, spec := range d.Specs {
						t := spec.(*ast.TypeSpec)
						owner := prefix(l.modulePath, typed) + t.Name.Name
						l.declare(owner, t.Name.Pos())
						if iface, ok := t.Type.(*ast.InterfaceType); ok {
							for _, field := range iface.Methods.List {
								for _, method := range field.Names {
									l.declare(owner+"."+method.Name, method.Pos())
								}
							}
						}
					}
				}
				if d.Tok != token.VAR {
					continue
				}
				for _, spec := range d.Specs {
					v := spec.(*ast.ValueSpec)
					for i, expr := range v.Values {
						rawName := v.Names[i].Name
						if rawName == "_" {
							blankIndex++
							rawName = fmt.Sprintf("_#%d", blankIndex)
						}
						name := prefix(l.modulePath, typed) + rawName
						if hasInitCall(expr) {
							l.record(name, v.Names[i].Pos(), v.End(), false, true)
							if err := l.recordCallSites(name, expr, fileAnnotations, matchedLines, seenCallerSites); err != nil {
								return nil, err
							}
						}
						if err := l.literals(name, expr, fileAnnotations, matchedLines, seenCallerSites); err != nil {
							return nil, err
						}
					}
				}
			}
		}
		for line, id := range fileAnnotations {
			if !matchedLines[line] {
				fileName := l.fset.PositionFor(file.Pos(), false).Filename
				return nil, fmt.Errorf("%s:%d: @call %q did not match any call expression inside a body", fileName, line, id)
			}
		}
	}
	return typed, nil
}

func (l *loader) declare(name string, where token.Pos) {
	pos := l.fset.PositionFor(where, false)
	l.result.Declarations[name] = Declaration{pos.Filename, pos.Offset}
}

func (l *loader) record(name string, where, end token.Pos, literal, initializer bool) {
	pos := l.fset.PositionFor(where, false)
	endPos := l.fset.PositionFor(end, false)
	l.result.Bodies = append(l.result.Bodies, Body{
		Name:        name,
		File:        pos.Filename,
		Start:       pos.Offset,
		End:         endPos.Offset,
		Line:        pos.Line,
		Literal:     literal,
		Initializer: initializer,
	})
}

func (l *loader) extractCallAnnotations(file *ast.File) (map[int]string, error) {
	annotations := make(map[int]string)
	for _, group := range file.Comments {
		for _, comment := range group.List {
			text := strings.TrimSpace(comment.Text)
			if strings.HasPrefix(text, "//") {
				text = strings.TrimSpace(strings.TrimPrefix(text, "//"))
			} else if strings.HasPrefix(text, "/*") && strings.HasSuffix(text, "*/") {
				text = strings.TrimSpace(strings.TrimSuffix(strings.TrimPrefix(text, "/*"), "*/"))
			} else {
				continue
			}
			if !strings.HasPrefix(text, "@call ") {
				continue
			}
			id := strings.TrimSpace(strings.TrimPrefix(text, "@call "))
			if id == "" || strings.ContainsAny(id, " \t\r\n") {
				pos := l.fset.PositionFor(comment.Pos(), false)
				return nil, fmt.Errorf("%s:%d: invalid @call directive %q", pos.Filename, pos.Line, comment.Text)
			}
			pos := l.fset.PositionFor(comment.Pos(), false)
			if prev, exists := annotations[pos.Line]; exists {
				return nil, fmt.Errorf("%s:%d: duplicate @call annotation (%q and %q)", pos.Filename, pos.Line, prev, id)
			}
			annotations[pos.Line] = id
		}
	}
	return annotations, nil
}

func (l *loader) recordCallSites(caller string, root ast.Node, annotations map[int]string, matchedLines map[int]bool, seenCallerSites map[string]bool) error {
	if len(annotations) == 0 {
		return nil
	}
	var walkErr error
	ast.Inspect(root, func(n ast.Node) bool {
		if walkErr != nil || n == nil {
			return false
		}
		if n != root {
			if _, isLit := n.(*ast.FuncLit); isLit {
				return false
			}
		}
		if call, ok := n.(*ast.CallExpr); ok {
			pos := l.fset.PositionFor(call.Pos(), false)
			if id, ok := annotations[pos.Line]; ok && !matchedLines[pos.Line] {
				key := caller + "\x00" + id
				if seenCallerSites[key] {
					walkErr = fmt.Errorf("%s:%d: duplicate @call %q in caller %q", pos.Filename, pos.Line, id, caller)
					return false
				}
				seenCallerSites[key] = true
				matchedLines[pos.Line] = true
				l.result.CallSites = append(l.result.CallSites, CallSite{
					ID:     id,
					Caller: caller,
					File:   pos.Filename,
					Start:  pos.Offset,
					Line:   pos.Line,
				})
				return false
			}
		}
		return true
	})
	return walkErr
}

func hasInitCall(node ast.Node) bool {
	found := false
	ast.Inspect(node, func(n ast.Node) bool {
		if found {
			return false
		}
		if _, isLit := n.(*ast.FuncLit); isLit {
			return false
		}
		if _, isCall := n.(*ast.CallExpr); isCall {
			found = true
			return false
		}
		return true
	})
	return found
}

func (l *loader) literals(owner string, node ast.Node, annotations map[int]string, matchedLines map[int]bool, seenCallerSites map[string]bool) error {
	ordinal := 0
	var walkErr error
	ast.Inspect(node, func(n ast.Node) bool {
		if walkErr != nil {
			return false
		}
		if lit, ok := n.(*ast.FuncLit); ok {
			ordinal++
			litName := fmt.Sprintf("%s.func%d", owner, ordinal)
			l.record(litName, lit.Pos(), lit.End(), true, false)
			if err := l.recordCallSites(litName, lit.Body, annotations, matchedLines, seenCallerSites); err != nil {
				walkErr = err
				return false
			}
		}
		return true
	})
	return walkErr
}

func check(dir, buildTags string) (Result, error) {
	fset := token.NewFileSet()
	ctx := build.Default
	fallback := importer.Default()
	if ctx.GOOS != runtime.GOOS || ctx.GOARCH != runtime.GOARCH {
		fallback = importer.ForCompiler(fset, "source", nil)
	}
	modPath := readModulePath(dir)
	l := loader{
		root: dir, modulePath: modPath, build: ctx, fset: fset, fallback: fallback,
		packages:  make(map[string]*types.Package),
		instances: make(map[*ast.Ident]types.Instance),
		bodies:    make(map[*types.Func]bool),
		result:    Result{Toolchain: runtime.Version(), Candidates: []Candidate{}, Declarations: make(map[string]Declaration)},
	}
	if buildTags != "" {
		l.build.BuildTags = strings.Split(buildTags, ",")
	}
	if _, err := l.Import(modPath); err != nil {
		return l.result, err
	}
	var concreteTypes, interfaceTypes []*types.Named
	for _, pkg := range l.packages {
		for _, name := range pkg.Scope().Names() {
			obj, ok := pkg.Scope().Lookup(name).(*types.TypeName)
			if !ok || obj.IsAlias() {
				continue
			}
			n, ok := obj.Type().(*types.Named)
			if !ok || n.TypeParams().Len() != 0 {
				continue
			}
			if types.IsInterface(n) {
				interfaceTypes = append(interfaceTypes, n)
			} else {
				concreteTypes = append(concreteTypes, n)
			}
		}
	}
	// Finite fixture instances. The origin supplies the shared source declaration.
	seen := make(map[string]bool)
	for _, inst := range l.instances {
		n, ok := types.Unalias(inst.Type).(*types.Named)
		if !ok || n.TypeArgs().Len() == 0 || n.Obj().Pkg() == nil || l.packages[n.Obj().Pkg().Path()] == nil || seen[n.String()] {
			continue
		}
		seen[n.String()] = true
		if types.IsInterface(n) {
			interfaceTypes = append(interfaceTypes, n)
		} else {
			concreteTypes = append(concreteTypes, n)
		}
	}
	for _, concrete := range concreteTypes {
		name := prefix(l.modulePath, concrete.Obj().Pkg()) + concrete.Obj().Name()
		for _, ifaceType := range interfaceTypes {
			interfaceName := prefix(l.modulePath, ifaceType.Obj().Pkg()) + ifaceType.Obj().Name()
			iface := ifaceType.Underlying().(*types.Interface)
			if !iface.IsMethodSet() {
				continue
			}
			iface.Complete()
			for _, receiver := range []types.Type{concrete, types.NewPointer(concrete)} {
				if !types.Implements(receiver, iface) {
					continue
				}
				methods := types.NewMethodSet(receiver)
				for i := 0; i < iface.NumMethods(); i++ {
					requirement := iface.Method(i)
					selection := methods.Lookup(requirement.Pkg(), requirement.Name())
					if selection == nil {
						return l.result, fmt.Errorf("missing compiler method selection")
					}
					selected, err := classify(l.modulePath, selection, l.bodies, l.packages)
					if err != nil {
						return l.result, err
					}
					l.result.Candidates = append(l.result.Candidates, Candidate{
						Receiver:  types.TypeString(receiver, func(p *types.Package) string { return strings.TrimSuffix(prefix(l.modulePath, p), ".") }),
						Concrete:  name,
						Interface: interfaceName,
						Contract:  interfaceName + "." + requirement.Name(),
						Selection: selected,
					})
				}
			}
		}
	}
	sort.Strings(l.result.Files)
	sort.Slice(l.result.CallSites, func(i, j int) bool {
		a, b := l.result.CallSites[i], l.result.CallSites[j]
		if a.File != b.File {
			return a.File < b.File
		}
		if a.Start != b.Start {
			return a.Start < b.Start
		}
		return a.ID < b.ID
	})
	sort.Slice(l.result.Candidates, func(i, j int) bool {
		a, b := l.result.Candidates[i], l.result.Candidates[j]
		if a.Contract != b.Contract {
			return a.Contract < b.Contract
		}
		if a.Concrete != b.Concrete {
			return a.Concrete < b.Concrete
		}
		return a.Receiver < b.Receiver
	})
	return l.result, nil
}

func main() {
	if len(os.Args) != 3 {
		fmt.Fprintln(os.Stderr, "usage: oracle DIRECTORY BUILD_TAGS")
		os.Exit(2)
	}
	result, err := check(os.Args[1], os.Args[2])
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	if err := json.NewEncoder(os.Stdout).Encode(result); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
