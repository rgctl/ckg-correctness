// Pure-stdlib Go live runtime call-edge tracer.
// Instruments a temporary copy of a Go fixture using zero-newline byte insertions
// after function/closure opening braces, preserving exact source line numbers so
// runtime.CallersFrames maps every stack frame to its canonical Go oracle body.
package main

import (
	"bytes"
	"fmt"
	"go/ast"
	"go/build"
	"go/parser"
	"go/token"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
)

type bodySpan struct {
	Name        string
	File        string
	Start       int
	End         int
	StartLine   int
	EndLine     int
	Initializer bool
	Literal     bool
}

func loadBodies(path string) ([]bodySpan, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	var out []bodySpan
	for _, line := range strings.Split(string(raw), "\n") {
		line = strings.TrimSpace(line)
		if line == "" {
			continue
		}
		parts := strings.Split(line, "\t")
		if len(parts) < 8 {
			continue
		}
		start, _ := strconv.Atoi(parts[2])
		end, _ := strconv.Atoi(parts[3])
		sline, _ := strconv.Atoi(parts[4])
		eline, _ := strconv.Atoi(parts[5])
		initFlag := parts[6] == "true"
		litFlag := parts[7] == "true"
		out = append(out, bodySpan{
			Name:        parts[0],
			File:        filepath.ToSlash(parts[1]),
			Start:       start,
			End:         end,
			StartLine:   sline,
			EndLine:     eline,
			Initializer: initFlag,
			Literal:     litFlag,
		})
	}
	return out, nil
}

func copyDir(src, dst string) error {
	return filepath.WalkDir(src, func(path string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		rel, err := filepath.Rel(src, path)
		if err != nil {
			return err
		}
		target := filepath.Join(dst, rel)
		if d.IsDir() {
			return os.MkdirAll(target, 0o755)
		}
		data, err := os.ReadFile(path)
		if err != nil {
			return err
		}
		return os.WriteFile(target, data, 0o644)
	})
}

const traceHelperTemplate = `package %s

import (
	"os"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"sync"
)

type __ckgSpan struct {
	name      string
	file      string
	startLine int
	endLine   int
	init      bool
	lit       bool
}

var (
	__ckgOnce   sync.Once
	__ckgSpans  []__ckgSpan
	__ckgOut    string
	__ckgMu     sync.Mutex
)

func __ckgLoadSpans() {
	__ckgOut = os.Getenv("CKG_TRACE_OUT")
	tsv := os.Getenv("CKG_TRACE_BODIES_TSV")
	raw, err := os.ReadFile(tsv)
	if err != nil {
		return
	}
	for _, line := range strings.Split(string(raw), "\n") {
		line = strings.TrimSpace(line)
		if line == "" {
			continue
		}
		parts := strings.Split(line, "\t")
		if len(parts) < 8 {
			continue
		}
		sl, _ := strconv.Atoi(parts[4])
		el, _ := strconv.Atoi(parts[5])
		__ckgSpans = append(__ckgSpans, __ckgSpan{
			name:      parts[0],
			file:      filepath.ToSlash(parts[1]),
			startLine: sl,
			endLine:   el,
			init:      parts[6] == "true",
			lit:       parts[7] == "true",
		})
	}
}

func __ckgResolveFrame(file string, line int, fnName string) string {
	norm := filepath.ToSlash(file)
	isPkgInit := strings.HasSuffix(fnName, ".init")
	best := ""
	bestSpan := 1<<30 - 1
	bestScore := -1
	for _, sp := range __ckgSpans {
		if !strings.HasSuffix(norm, "/"+sp.file) && norm != sp.file {
			continue
		}
		if line < sp.startLine || line > sp.endLine {
			continue
		}
		score := 0
		if isPkgInit && sp.init {
			score = 2
		} else if !isPkgInit && !sp.init {
			score = 1
		}
		width := sp.endLine - sp.startLine
		if score > bestScore || (score == bestScore && width < bestSpan) {
			best = sp.name
			bestSpan = width
			bestScore = score
		}
	}
	return best
}

func __ckgTraceEnter(callee string) {
	__ckgOnce.Do(__ckgLoadSpans)
	if __ckgOut == "" {
		return
	}
	var pcs [32]uintptr
	n := runtime.Callers(3, pcs[:])
	frames := runtime.CallersFrames(pcs[:n])
	var callers []string
	for {
		fr, more := frames.Next()
		if fr.File != "" && !strings.HasSuffix(filepath.ToSlash(fr.File), "/zzz_ckg_trace.go") {
			if cand := __ckgResolveFrame(fr.File, fr.Line, fr.Function); cand != "" && cand != callee {
				callers = append(callers, cand)
				if !strings.Contains(fr.Function, "-range") {
					break
				}
			}
		}
		if !more {
			break
		}
	}
	__ckgMu.Lock()
	defer __ckgMu.Unlock()
	f, err := os.OpenFile(__ckgOut, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0o644)
	if err != nil {
		return
	}
	defer f.Close()
	if len(callers) > 0 {
		for _, caller := range callers {
			_, _ = f.WriteString("EDGE\t" + caller + "\t" + callee + "\n")
		}
	} else {
		_, _ = f.WriteString("ROOTLESS\t" + callee + "\n")
	}
	_, _ = f.WriteString("ENTER\t" + callee + "\n")
}
`

type insertion struct {
	offset int
	text   string
}

func instrumentDir(tmpDir string, buildTags string, bodies []bodySpan) error {
	// Index bodies by normalized relative file path.
	byFile := map[string][]bodySpan{}
	for _, b := range bodies {
		byFile[b.File] = append(byFile[b.File], b)
	}

	bctx := build.Default
	if buildTags != "" {
		bctx.BuildTags = strings.Fields(buildTags)
	}
	if os.Getenv("CGO_ENABLED") == "0" {
		bctx.CgoEnabled = false
	} else if os.Getenv("CGO_ENABLED") == "1" {
		bctx.CgoEnabled = true
	}

	pkgDirs := map[string]string{} // dir -> package name

	err := filepath.WalkDir(tmpDir, func(path string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if d.IsDir() || !strings.HasSuffix(d.Name(), ".go") || strings.HasSuffix(d.Name(), "_test.go") {
			return nil
		}
		dir := filepath.Dir(path)
		match, matchErr := bctx.MatchFile(dir, d.Name())
		if matchErr != nil || !match {
			return nil
		}
		rel, err := filepath.Rel(tmpDir, path)
		if err != nil {
			return err
		}
		relSlash := filepath.ToSlash(rel)
		raw, err := os.ReadFile(path)
		if err != nil {
			return err
		}
		fset := token.NewFileSet()
		parsed, err := parser.ParseFile(fset, path, raw, 0)
		if err != nil {
			return fmt.Errorf("parsing %s: %w", relSlash, err)
		}
		pkgDirs[dir] = parsed.Name.Name

		fileBodies := byFile[relSlash]
		if len(fileBodies) == 0 {
			return nil
		}

		// Match each FuncDecl and FuncLit opening brace against oracle bodies by byte offset.
		var inserts []insertion
		matchBody := func(startOffset int, isLit bool) string {
			best := ""
			bestDist := 1<<30 - 1
			for _, b := range fileBodies {
				if b.Literal != isLit {
					continue
				}
				dist := b.Start - startOffset
				if dist < 0 {
					dist = -dist
				}
				if dist <= 2 && dist < bestDist {
					best = b.Name
					bestDist = dist
				}
			}
			return best
		}

		ast.Inspect(parsed, func(n ast.Node) bool {
			switch fn := n.(type) {
			case *ast.FuncDecl:
				if fn.Body != nil {
					startOff := fset.Position(fn.Pos()).Offset
					braceOff := fset.Position(fn.Body.Lbrace).Offset
					if name := matchBody(startOff, false); name != "" && braceOff >= 0 && braceOff < len(raw) {
						inserts = append(inserts, insertion{
							offset: braceOff + 1,
							text:   fmt.Sprintf(" __ckgTraceEnter(%q);", name),
						})
					}
				}
			case *ast.FuncLit:
				if fn.Body != nil {
					startOff := fset.Position(fn.Pos()).Offset
					braceOff := fset.Position(fn.Body.Lbrace).Offset
					if name := matchBody(startOff, true); name != "" && braceOff >= 0 && braceOff < len(raw) {
						inserts = append(inserts, insertion{
							offset: braceOff + 1,
							text:   fmt.Sprintf(" __ckgTraceEnter(%q);", name),
						})
					}
				}
			}
			return true
		})

		if len(inserts) > 0 {
			sort.Slice(inserts, func(i, j int) bool {
				return inserts[i].offset > inserts[j].offset
			})
			buf := append([]byte(nil), raw...)
			for _, ins := range inserts {
				var next bytes.Buffer
				next.Write(buf[:ins.offset])
				next.WriteString(ins.text)
				next.Write(buf[ins.offset:])
				buf = next.Bytes()
			}
			if err := os.WriteFile(path, buf, 0o644); err != nil {
				return err
			}
		}
		return nil
	})
	if err != nil {
		return err
	}

	for dir, pkgName := range pkgDirs {
		helperPath := filepath.Join(dir, "zzz_ckg_trace.go")
		if err := os.WriteFile(helperPath, []byte(fmt.Sprintf(traceHelperTemplate, pkgName)), 0o644); err != nil {
			return err
		}
	}
	return nil
}

func main() {
	if len(os.Args) < 4 {
		fmt.Fprintln(os.Stderr, "usage: go-tracer <src_dir> <build_tags> <bodies_tsv> [args...]")
		os.Exit(2)
	}
	srcDir := os.Args[1]
	buildTags := os.Args[2]
	bodiesTsv := os.Args[3]
	extraArgs := os.Args[4:]

	bodies, err := loadBodies(bodiesTsv)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}

	tmpDir, err := os.MkdirTemp("", "ckg-go-trace-*")
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	defer os.RemoveAll(tmpDir)

	workDir := filepath.Join(tmpDir, "src")
	if err := copyDir(srcDir, workDir); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	if err := instrumentDir(workDir, buildTags, bodies); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}

	binPath := filepath.Join(tmpDir, "fixture_bin")
	buildArgs := []string{"build"}
	if buildTags != "" {
		buildArgs = append(buildArgs, "-tags", buildTags)
	}
	buildArgs = append(buildArgs, "-o", binPath, ".")

	buildCmd := exec.Command("go", buildArgs...)
	buildCmd.Dir = workDir
	buildCmd.Env = os.Environ()
	if out, err := buildCmd.CombinedOutput(); err != nil {
		fmt.Fprintf(os.Stderr, "go build instrumented fixture failed: %v\n%s\n", err, string(out))
		os.Exit(1)
	}

	traceOut := filepath.Join(tmpDir, "trace.log")
	runCmd := exec.Command(binPath, extraArgs...)
	runCmd.Dir = workDir
	runCmd.Env = append(os.Environ(),
		"CKG_TRACE_BODIES_TSV="+bodiesTsv,
		"CKG_TRACE_OUT="+traceOut,
	)
	if out, err := runCmd.CombinedOutput(); err != nil {
		fmt.Fprintf(os.Stderr, "instrumented fixture execution failed: %v\n%s\n", err, string(out))
		os.Exit(1)
	}

	rawTrace, err := os.ReadFile(traceOut)
	if err != nil {
		fmt.Fprintf(os.Stderr, "reading trace output: %v\n", err)
		os.Exit(1)
	}

	edges := map[string]bool{}
	entered := []string{}
	enteredSet := map[string]bool{}
	for _, line := range strings.Split(string(rawTrace), "\n") {
		line = strings.TrimSpace(line)
		if line == "" {
			continue
		}
		parts := strings.Split(line, "\t")
		switch parts[0] {
		case "EDGE":
			if len(parts) == 3 {
				edges[parts[1]+"\t"+parts[2]] = true
			}
		case "ROOTLESS":
			if len(parts) == 2 {
				callee := parts[1]
				for _, prior := range entered {
					if prior != callee {
						edges[prior+"\t"+callee] = true
					}
				}
			}
		case "ENTER":
			if len(parts) == 2 && !enteredSet[parts[1]] {
				enteredSet[parts[1]] = true
				entered = append(entered, parts[1])
			}
		}
	}

	sorted := make([]string, 0, len(edges))
	for e := range edges {
		sorted = append(sorted, e)
	}
	sort.Strings(sorted)
	for _, e := range sorted {
		fmt.Println("EDGE\t" + e)
	}
}
