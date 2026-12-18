// Independent Java fixture oracle backed by the JDK Compiler Tree API (javac).
import com.sun.source.tree.*;
import com.sun.source.util.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.regex.*;
import javax.lang.model.element.*;
import javax.lang.model.type.*;
import javax.lang.model.util.*;
import javax.tools.*;

public final class JavaOracle {
    private static final Pattern CALL_DIRECTIVE = Pattern.compile("//\\s*@call\\s+([A-Za-z0-9_.-]+)");

    private static final class Body {
        final String name;
        final String file;
        final int start;
        final int end;
        final int line;
        final boolean initializer;
        final boolean literal;

        Body(String name, String file, int start, int end, int line, boolean initializer, boolean literal) {
            this.name = name;
            this.file = file;
            this.start = start;
            this.end = end;
            this.line = line;
            this.initializer = initializer;
            this.literal = literal;
        }
    }

    private static final class CallSite {
        final String id;
        final String caller;
        final String file;
        final int start;
        final int line;

        CallSite(String id, String caller, String file, int start, int line) {
            this.id = id;
            this.caller = caller;
            this.file = file;
            this.start = start;
            this.line = line;
        }
    }

    private static final class Candidate {
        final String receiver;
        final String concrete;
        final String iface;
        final String contract;
        final String selectionKind;
        final String selectionName;

        Candidate(String receiver, String concrete, String iface, String contract, String selectionKind, String selectionName) {
            this.receiver = receiver;
            this.concrete = concrete;
            this.iface = iface;
            this.contract = contract;
            this.selectionKind = selectionKind;
            this.selectionName = selectionName;
        }
    }

    private static int charOffsetToByteOffset(String content, long charPos) {
        if (charPos <= 0) {
            return 0;
        }
        int clamped = (int) Math.min(charPos, content.length());
        return content.substring(0, clamped).getBytes(StandardCharsets.UTF_8).length;
    }

    private static String jsonEscape(String s) {
        StringBuilder sb = new StringBuilder(s.length() + 8);
        sb.append('"');
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '"' -> sb.append("\\\"");
                case '\\' -> sb.append("\\\\");
                case '\b' -> sb.append("\\b");
                case '\f' -> sb.append("\\f");
                case '\n' -> sb.append("\\n");
                case '\r' -> sb.append("\\r");
                case '\t' -> sb.append("\\t");
                default -> {
                    if (c < 0x20) {
                        sb.append(String.format("\\u%04x", (int) c));
                    } else {
                        sb.append(c);
                    }
                }
            }
        }
        sb.append('"');
        return sb.toString();
    }

    private static String simpleTypeName(TypeMirror type) {
        return switch (type.getKind()) {
            case BOOLEAN -> "boolean";
            case BYTE -> "byte";
            case SHORT -> "short";
            case INT -> "int";
            case LONG -> "long";
            case CHAR -> "char";
            case FLOAT -> "float";
            case DOUBLE -> "double";
            case VOID -> "void";
            case ARRAY -> simpleTypeName(((ArrayType) type).getComponentType()) + "[]";
            case DECLARED -> ((DeclaredType) type).asElement().getSimpleName().toString();
            case TYPEVAR -> ((TypeVariable) type).asElement().getSimpleName().toString();
            default -> type.toString();
        };
    }

    private static String formatParamList(ExecutableElement elem) {
        List<? extends VariableElement> params = elem.getParameters();
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < params.size(); i++) {
            if (i > 0) sb.append(',');
            TypeMirror tm = params.get(i).asType();
            if (elem.isVarArgs() && i == params.size() - 1 && tm instanceof ArrayType at) {
                sb.append(simpleTypeName(at.getComponentType())).append("...");
            } else {
                sb.append(simpleTypeName(tm));
            }
        }
        return sb.toString();
    }

    private static String packagePrefix(TypeElement type) {
        Element cur = type;
        while (cur != null && cur.getKind() != ElementKind.PACKAGE) {
            cur = cur.getEnclosingElement();
        }
        if (cur instanceof PackageElement pkg && !pkg.isUnnamed()) {
            String name = pkg.getQualifiedName().toString();
            if (!name.equals("fixture") && !name.equals("cpgspec")) {
                return name + ".";
            }
        }
        return "";
    }

    private static List<Path> collectJavaFiles(Path root, Integer multiReleaseVersion) throws IOException {
        Map<String, Path> chosen = new TreeMap<>();
        Path versionsDir = root.resolve("META-INF").resolve("versions");
        try (var stream = Files.walk(root)) {
            stream.filter(Files::isRegularFile)
                .filter(p -> p.toString().endsWith(".java"))
                .sorted()
                .forEach(p -> {
                    Path rel = root.relativize(p);
                    String relStr = rel.toString().replace('\\', '/');
                    if (relStr.startsWith("META-INF/versions/")) {
                        return;
                    }
                    chosen.put(relStr, p);
                });
        }
        if (multiReleaseVersion != null && Files.isDirectory(versionsDir)) {
            List<Integer> available = new ArrayList<>();
            try (var ds = Files.list(versionsDir)) {
                ds.filter(Files::isDirectory).forEach(d -> {
                    try {
                        int v = Integer.parseInt(d.getFileName().toString());
                        if (v <= multiReleaseVersion) {
                            available.add(v);
                        }
                    } catch (NumberFormatException ignored) {
                    }
                });
            }
            Collections.sort(available);
            for (int v : available) {
                Path vRoot = versionsDir.resolve(Integer.toString(v));
                try (var stream = Files.walk(vRoot)) {
                    stream.filter(Files::isRegularFile)
                        .filter(p -> p.toString().endsWith(".java"))
                        .sorted()
                        .forEach(p -> {
                            String relStr = vRoot.relativize(p).toString().replace('\\', '/');
                            chosen.put(relStr, p);
                        });
                }
            }
        }
        return new ArrayList<>(chosen.values());
    }

    public static void main(String[] args) throws Exception {
        if (args.length < 2) {
            System.err.println("usage: JavaOracle <src_dir> <release> [multi_release_version]");
            System.exit(2);
        }
        Path srcDir = Paths.get(args[0]).toAbsolutePath().normalize();
        String release = args[1];
        Integer multiRelease = args.length >= 3 && !args[2].isEmpty() ? Integer.parseInt(args[2]) : null;

        List<Path> files = collectJavaFiles(srcDir, multiRelease);
        if (files.isEmpty()) {
            System.err.println("no .java files found in " + srcDir);
            System.exit(1);
        }

        JavaCompiler compiler = ToolProvider.getSystemJavaCompiler();
        if (compiler == null) {
            System.err.println("no system JavaCompiler available (JDK required)");
            System.exit(1);
        }

        Path tmpOut = Files.createTempDirectory("java-oracle-out-");
        try {
            DiagnosticCollector<JavaFileObject> diagnostics = new DiagnosticCollector<>();
            try (StandardJavaFileManager fm = compiler.getStandardFileManager(diagnostics, null, StandardCharsets.UTF_8)) {
                Iterable<? extends JavaFileObject> units = fm.getJavaFileObjectsFromPaths(files);
                List<String> options = new ArrayList<>();
                options.add("--release");
                options.add(release);
                options.add("-Xlint:-options");
                options.add("-proc:none");
                options.add("-d");
                options.add(tmpOut.toString());

                JavacTask task = (JavacTask) compiler.getTask(null, fm, diagnostics, options, null, units);
                Iterable<? extends CompilationUnitTree> parsed = task.parse();
                task.analyze();

                List<Diagnostic<? extends JavaFileObject>> errors = new ArrayList<>();
                for (Diagnostic<? extends JavaFileObject> d : diagnostics.getDiagnostics()) {
                    if (d.getKind() == Diagnostic.Kind.ERROR) {
                        errors.add(d);
                    }
                }
                if (!errors.isEmpty()) {
                    for (Diagnostic<? extends JavaFileObject> d : errors) {
                        System.err.println(d.toString());
                    }
                    System.exit(1);
                }

                Trees trees = Trees.instance(task);
                Types types = task.getTypes();
                Elements elements = task.getElements();
                SourcePositions positions = trees.getSourcePositions();

                Map<Path, String> fileContents = new HashMap<>();
                Map<Path, String> fileRelPaths = new HashMap<>();
                List<String> relFileList = new ArrayList<>();
                for (Path p : files) {
                    Path norm = p.toAbsolutePath().normalize();
                    String rel = srcDir.relativize(norm).toString().replace('\\', '/');
                    fileContents.put(norm, Files.readString(norm, StandardCharsets.UTF_8));
                    fileRelPaths.put(norm, rel);
                    relFileList.add(rel);
                }
                Collections.sort(relFileList);

                Map<TypeElement, String> typeNames = new LinkedHashMap<>();
                Map<ExecutableElement, String> methodBodyNames = new LinkedHashMap<>();
                Set<TypeElement> sourceTypes = new LinkedHashSet<>();
                List<Body> bodies = new ArrayList<>();
                List<CallSite> callSites = new ArrayList<>();

                // Pass 1: assign canonical names to all declared types and methods in source units.
                for (CompilationUnitTree cu : parsed) {
                    Path cuPath = Paths.get(cu.getSourceFile().toUri()).toAbsolutePath().normalize();
                    String content = fileContents.get(cuPath);
                    String relFile = fileRelPaths.get(cuPath);
                    LineMap lineMap = cu.getLineMap();

                    // Pre-scan @call directives by line number.
                    Map<Integer, String> callTagByLine = new HashMap<>();
                    String[] lines = content.split("\n", -1);
                    for (int idx = 0; idx < lines.length; idx++) {
                        Matcher m = CALL_DIRECTIVE.matcher(lines[idx]);
                        if (m.find()) {
                            callTagByLine.put(idx + 1, m.group(1));
                        }
                    }

                    new TreePathScanner<Void, Void>() {
                        final Deque<String> typeStack = new ArrayDeque<>();
                        final Deque<String> bodyStack = new ArrayDeque<>();
                        final Map<String, Integer> anonCounters = new HashMap<>();
                        final Map<String, Integer> clinitCounters = new HashMap<>();
                        final Map<String, Integer> instinitCounters = new HashMap<>();
                        final Map<String, Integer> lambdaCounters = new HashMap<>();
                        final Set<Integer> matchedCallLines = new HashSet<>();

                        private String currentTypeName() {
                            return typeStack.isEmpty() ? "" : typeStack.peek();
                        }

                        private Map<String, Integer> countMethodOverloads(TypeElement te) {
                            Map<String, Integer> counts = new HashMap<>();
                            for (Element enc : te.getEnclosedElements()) {
                                if (enc instanceof ExecutableElement ee
                                    && (ee.getKind() == ElementKind.METHOD || ee.getKind() == ElementKind.CONSTRUCTOR)) {
                                    String key = ee.getKind() == ElementKind.CONSTRUCTOR
                                        ? "<init>"
                                        : ee.getSimpleName().toString();
                                    counts.merge(key, 1, Integer::sum);
                                }
                            }
                            return counts;
                        }

                        private String buildMethodName(String owner, ExecutableElement ee, Map<String, Integer> overloads) {
                            String base = ee.getKind() == ElementKind.CONSTRUCTOR
                                ? "<init>"
                                : ee.getSimpleName().toString();
                            int count = overloads.getOrDefault(base, 1);
                            if (count > 1) {
                                return owner + "." + base + "(" + formatParamList(ee) + ")";
                            }
                            return owner + "." + base;
                        }

                        @Override
                        public Void visitClass(ClassTree node, Void p) {
                            Element elem = trees.getElement(getCurrentPath());
                            String name;
                            if (elem instanceof TypeElement te) {
                                sourceTypes.add(te);
                                String simple = node.getSimpleName().toString();
                                if (simple.isEmpty()) {
                                    // Anonymous class or enum constant class body
                                    Tree parent = getCurrentPath().getParentPath().getLeaf();
                                    if (parent instanceof NewClassTree) {
                                        Tree grandParent = getCurrentPath().getParentPath().getParentPath().getLeaf();
                                        if (grandParent instanceof VariableTree vt
                                            && trees.getElement(getCurrentPath().getParentPath().getParentPath()) instanceof VariableElement ve
                                            && ve.getKind() == ElementKind.ENUM_CONSTANT) {
                                            name = currentTypeName() + "$" + vt.getName();
                                        } else {
                                            String parentScope = currentTypeName();
                                            int idx = anonCounters.merge(parentScope, 1, Integer::sum);
                                            name = parentScope + "$" + idx;
                                        }
                                    } else {
                                        String parentScope = currentTypeName();
                                        int idx = anonCounters.merge(parentScope, 1, Integer::sum);
                                        name = parentScope + "$" + idx;
                                    }
                                } else if (typeStack.isEmpty()) {
                                    name = packagePrefix(te) + simple;
                                } else if (!bodyStack.isEmpty()) {
                                    name = bodyStack.peek() + "$" + simple;
                                } else {
                                    name = currentTypeName() + "." + simple;
                                }
                                typeNames.put(te, name);
                            } else {
                                name = currentTypeName() + "." + node.getSimpleName();
                            }

                            typeStack.push(name);
                            super.visitClass(node, p);
                            if (elem instanceof TypeElement te && te.getKind() == ElementKind.RECORD) {
                                long cStart = positions.getStartPosition(cu, node);
                                long cEnd = positions.getEndPosition(cu, node);
                                if (cStart >= 0 && cEnd >= 0) {
                                    int startByte = charOffsetToByteOffset(content, cStart);
                                    int endByte = charOffsetToByteOffset(content, cEnd);
                                    int line = (int) lineMap.getLineNumber(cStart);
                                    Map<String, Integer> overloads = countMethodOverloads(te);
                                    for (RecordComponentElement rce : te.getRecordComponents()) {
                                        ExecutableElement acc = rce.getAccessor();
                                        if (acc != null && !methodBodyNames.containsKey(acc)) {
                                            String accName = buildMethodName(name, acc, overloads);
                                            methodBodyNames.put(acc, accName);
                                            bodies.add(new Body(accName, relFile, startByte, endByte, line, false, false));
                                        }
                                    }
                                }
                            }
                            typeStack.pop();
                            return null;
                        }

                        @Override
                        public Void visitMethod(MethodTree node, Void p) {
                            Element elem = trees.getElement(getCurrentPath());
                            long startPos = positions.getStartPosition(cu, node);
                            long endPos = positions.getEndPosition(cu, node);
                            if (startPos < 0 || endPos < 0) {
                                // Synthetic default constructor or record accessor
                                return null;
                            }
                            String owner = currentTypeName();
                            String name;
                            if (elem instanceof ExecutableElement ee && ee.getEnclosingElement() instanceof TypeElement te) {
                                Map<String, Integer> overloads = countMethodOverloads(te);
                                name = buildMethodName(owner, ee, overloads);
                                methodBodyNames.put(ee, name);
                            } else {
                                name = owner + "." + node.getName();
                            }

                            if (node.getBody() != null) {
                                int startByte = charOffsetToByteOffset(content, startPos);
                                int endByte = charOffsetToByteOffset(content, endPos);
                                int line = (int) lineMap.getLineNumber(startPos);
                                bodies.add(new Body(name, relFile, startByte, endByte, line, false, false));
                            }

                            bodyStack.push(name);
                            super.visitMethod(node, p);
                            bodyStack.pop();
                            return null;
                        }

                        @Override
                        public Void visitBlock(BlockTree node, Void p) {
                            Tree parent = getCurrentPath().getParentPath().getLeaf();
                            if (parent instanceof ClassTree) {
                                long startPos = positions.getStartPosition(cu, node);
                                long endPos = positions.getEndPosition(cu, node);
                                if (startPos >= 0 && endPos >= 0) {
                                    String owner = currentTypeName();
                                    String name;
                                    if (node.isStatic()) {
                                        int idx = clinitCounters.merge(owner, 1, Integer::sum);
                                        name = owner + ".<clinit>#" + idx;
                                    } else {
                                        int idx = instinitCounters.merge(owner, 1, Integer::sum);
                                        name = owner + ".<instinit>#" + idx;
                                    }
                                    int startByte = charOffsetToByteOffset(content, startPos);
                                    int endByte = charOffsetToByteOffset(content, endPos);
                                    int line = (int) lineMap.getLineNumber(startPos);
                                    bodies.add(new Body(name, relFile, startByte, endByte, line, true, false));
                                    bodyStack.push(name);
                                    super.visitBlock(node, p);
                                    bodyStack.pop();
                                    return null;
                                }
                            }
                            return super.visitBlock(node, p);
                        }

                        @Override
                        public Void visitVariable(VariableTree node, Void p) {
                            Tree parent = getCurrentPath().getParentPath().getLeaf();
                            if (parent instanceof ClassTree && node.getInitializer() != null) {
                                Element elem = trees.getElement(getCurrentPath());
                                if (elem instanceof VariableElement ve && ve.getKind() == ElementKind.FIELD) {
                                    long startPos = positions.getStartPosition(cu, node);
                                    long endPos = positions.getEndPosition(cu, node);
                                    if (startPos >= 0 && endPos >= 0) {
                                        String name = currentTypeName() + "." + node.getName();
                                        int startByte = charOffsetToByteOffset(content, startPos);
                                        int endByte = charOffsetToByteOffset(content, endPos);
                                        int line = (int) lineMap.getLineNumber(startPos);
                                        bodies.add(new Body(name, relFile, startByte, endByte, line, true, false));
                                        bodyStack.push(name);
                                        super.visitVariable(node, p);
                                        bodyStack.pop();
                                        return null;
                                    }
                                }
                            }
                            return super.visitVariable(node, p);
                        }

                        @Override
                        public Void visitLambdaExpression(LambdaExpressionTree node, Void p) {
                            long startPos = positions.getStartPosition(cu, node);
                            long endPos = positions.getEndPosition(cu, node);
                            String enclosing = bodyStack.isEmpty() ? currentTypeName() : bodyStack.peek();
                            int idx = lambdaCounters.merge(enclosing, 1, Integer::sum);
                            String name = enclosing + "$lambda" + idx;
                            if (startPos >= 0 && endPos >= 0) {
                                int startByte = charOffsetToByteOffset(content, startPos);
                                int endByte = charOffsetToByteOffset(content, endPos);
                                int line = (int) lineMap.getLineNumber(startPos);
                                bodies.add(new Body(name, relFile, startByte, endByte, line, false, true));
                            }
                            bodyStack.push(name);
                            super.visitLambdaExpression(node, p);
                            bodyStack.pop();
                            return null;
                        }

                        private void maybeRecordCallSite(Tree node) {
                            if (bodyStack.isEmpty()) return;
                            long startPos = positions.getStartPosition(cu, node);
                            if (startPos < 0) return;
                            int line = (int) lineMap.getLineNumber(startPos);
                            String tag = callTagByLine.get(line);
                            if (tag != null && matchedCallLines.add(line)) {
                                int startByte = charOffsetToByteOffset(content, startPos);
                                callSites.add(new CallSite(tag, bodyStack.peek(), relFile, startByte, line));
                            }
                        }

                        @Override
                        public Void visitMethodInvocation(MethodInvocationTree node, Void p) {
                            maybeRecordCallSite(node);
                            return super.visitMethodInvocation(node, p);
                        }

                        @Override
                        public Void visitNewClass(NewClassTree node, Void p) {
                            maybeRecordCallSite(node);
                            return super.visitNewClass(node, p);
                        }

                        @Override
                        public Void visitMemberReference(MemberReferenceTree node, Void p) {
                            maybeRecordCallSite(node);
                            return super.visitMemberReference(node, p);
                        }
                    }.scan(cu, null);
                }

                // Pass 2: compute compiler-resolved virtual/interface dispatch candidates.
                List<Candidate> candidates = new ArrayList<>();
                Set<String> seenCandidates = new HashSet<>();
                for (TypeElement iface : sourceTypes) {
                    boolean isDispatchContract =
                        iface.getKind() == ElementKind.INTERFACE
                            || (iface.getKind() == ElementKind.CLASS && !iface.getModifiers().contains(Modifier.FINAL))
                            || iface.getKind() == ElementKind.ENUM;
                    if (!isDispatchContract) continue;

                    List<ExecutableElement> contractMethods = new ArrayList<>();
                    for (Element enc : iface.getEnclosedElements()) {
                        if (enc instanceof ExecutableElement ee
                            && ee.getKind() == ElementKind.METHOD
                            && !ee.getModifiers().contains(Modifier.STATIC)
                            && !ee.getModifiers().contains(Modifier.PRIVATE)) {
                            contractMethods.add(ee);
                        }
                    }
                    if (contractMethods.isEmpty()) continue;

                    TypeMirror ifaceErased = types.erasure(iface.asType());
                    for (TypeElement cls : sourceTypes) {
                        if (cls.equals(iface)) continue;
                        if (cls.getKind() == ElementKind.INTERFACE) continue;
                        if (cls.getModifiers().contains(Modifier.ABSTRACT)) continue;
                        if (!types.isAssignable(types.erasure(cls.asType()), ifaceErased)) continue;

                        String clsName = typeNames.get(cls);
                        String ifaceName = typeNames.get(iface);
                        if (clsName == null || ifaceName == null) continue;

                        for (ExecutableElement contractMethod : contractMethods) {
                            String contractName = methodBodyNames.getOrDefault(
                                contractMethod,
                                ifaceName + "." + contractMethod.getSimpleName()
                            );
                            ExecutableElement resolved = resolveImplementation(cls, contractMethod, elements, types);
                            if (resolved == null) continue;
                            String implName = methodBodyNames.get(resolved);
                            if (implName == null) continue;
                            String key = clsName + "|" + ifaceName + "|" + contractName + "|" + implName;
                            if (seenCandidates.add(key)) {
                                candidates.add(new Candidate(
                                    clsName, clsName, ifaceName, contractName, "body", implName
                                ));
                            }
                        }
                    }
                }

                bodies.sort(Comparator.comparing((Body b) -> b.name).thenComparing(b -> b.file).thenComparingInt(b -> b.start));
                callSites.sort(Comparator.comparing((CallSite c) -> c.caller).thenComparing(c -> c.id));
                candidates.sort(Comparator.comparing((Candidate c) -> c.contract).thenComparing(c -> c.concrete).thenComparing(c -> c.selectionName));

                // Emit OracleOutput JSON
                StringBuilder out = new StringBuilder(8192);
                out.append("{\n");
                out.append("  \"toolchain\": ").append(jsonEscape("javac " + Runtime.version())).append(",\n");
                out.append("  \"files\": [");
                for (int i = 0; i < relFileList.size(); i++) {
                    if (i > 0) out.append(", ");
                    out.append(jsonEscape(relFileList.get(i)));
                }
                out.append("],\n");
                out.append("  \"bodies\": [\n");
                for (int i = 0; i < bodies.size(); i++) {
                    Body b = bodies.get(i);
                    out.append("    {\"name\": ").append(jsonEscape(b.name))
                        .append(", \"file\": ").append(jsonEscape(b.file))
                        .append(", \"start\": ").append(b.start)
                        .append(", \"end\": ").append(b.end)
                        .append(", \"line\": ").append(b.line);
                    if (b.initializer) out.append(", \"initializer\": true");
                    if (b.literal) out.append(", \"literal\": true");
                    out.append("}").append(i + 1 < bodies.size() ? ",\n" : "\n");
                }
                out.append("  ],\n");
                out.append("  \"call_sites\": [\n");
                for (int i = 0; i < callSites.size(); i++) {
                    CallSite c = callSites.get(i);
                    out.append("    {\"id\": ").append(jsonEscape(c.id))
                        .append(", \"caller\": ").append(jsonEscape(c.caller))
                        .append(", \"file\": ").append(jsonEscape(c.file))
                        .append(", \"start\": ").append(c.start)
                        .append(", \"line\": ").append(c.line)
                        .append("}").append(i + 1 < callSites.size() ? ",\n" : "\n");
                }
                out.append("  ],\n");
                out.append("  \"candidates\": [\n");
                for (int i = 0; i < candidates.size(); i++) {
                    Candidate c = candidates.get(i);
                    out.append("    {\"receiver\": ").append(jsonEscape(c.receiver))
                        .append(", \"concrete\": ").append(jsonEscape(c.concrete))
                        .append(", \"interface\": ").append(jsonEscape(c.iface))
                        .append(", \"contract\": ").append(jsonEscape(c.contract))
                        .append(", \"selection\": {\"kind\": ").append(jsonEscape(c.selectionKind))
                        .append(", \"name\": ").append(jsonEscape(c.selectionName))
                        .append("}}").append(i + 1 < candidates.size() ? ",\n" : "\n");
                }
                out.append("  ]\n");
                out.append("}\n");
                System.out.print(out);
            }
        } finally {
            deleteRecursive(tmpOut);
        }
    }

    private static ExecutableElement resolveImplementation(
        TypeElement cls,
        ExecutableElement contractMethod,
        Elements elements,
        Types types
    ) {
        // 1. Check class and superclass hierarchy first (class wins over interface defaults per JLS 8.4.8).
        TypeElement cur = cls;
        while (cur != null) {
            for (Element enc : cur.getEnclosedElements()) {
                if (enc instanceof ExecutableElement ee
                    && ee.getKind() == ElementKind.METHOD
                    && !ee.getModifiers().contains(Modifier.ABSTRACT)
                    && !ee.getModifiers().contains(Modifier.STATIC)
                    && (ee.equals(contractMethod) || elements.overrides(ee, contractMethod, cls))) {
                    return ee;
                }
            }
            TypeMirror sup = cur.getSuperclass();
            if (sup instanceof DeclaredType dt && dt.asElement() instanceof TypeElement superTe) {
                cur = superTe;
            } else {
                cur = null;
            }
        }
        // 2. Fall back to most-specific default interface method across superinterfaces.
        List<ExecutableElement> defaults = new ArrayList<>();
        Set<TypeElement> visited = new HashSet<>();
        Deque<TypeElement> queue = new ArrayDeque<>();
        queue.add(cls);
        while (!queue.isEmpty()) {
            TypeElement t = queue.poll();
            if (!visited.add(t)) continue;
            if (t.getKind() == ElementKind.INTERFACE) {
                for (Element enc : t.getEnclosedElements()) {
                    if (enc instanceof ExecutableElement ee
                        && ee.getKind() == ElementKind.METHOD
                        && ee.getModifiers().contains(Modifier.DEFAULT)
                        && (ee.equals(contractMethod) || elements.overrides(ee, contractMethod, cls))) {
                        defaults.add(ee);
                    }
                }
            }
            if (t.getSuperclass() instanceof DeclaredType dt && dt.asElement() instanceof TypeElement st) {
                queue.add(st);
            }
            for (TypeMirror iface : t.getInterfaces()) {
                if (iface instanceof DeclaredType dt && dt.asElement() instanceof TypeElement it) {
                    queue.add(it);
                }
            }
        }
        if (defaults.isEmpty()) return null;
        if (defaults.size() == 1) return defaults.get(0);
        // Pick most-specific default interface (subinterface wins over superinterface).
        for (ExecutableElement cand : defaults) {
            TypeElement candOwner = (TypeElement) cand.getEnclosingElement();
            boolean mostSpecific = true;
            for (ExecutableElement other : defaults) {
                if (other == cand) continue;
                TypeElement otherOwner = (TypeElement) other.getEnclosingElement();
                if (!types.isAssignable(types.erasure(candOwner.asType()), types.erasure(otherOwner.asType()))) {
                    mostSpecific = false;
                    break;
                }
            }
            if (mostSpecific) return cand;
        }
        return defaults.get(0);
    }

    private static void deleteRecursive(Path path) {
        if (!Files.exists(path)) return;
        try (var stream = Files.walk(path)) {
            stream.sorted(Comparator.reverseOrder()).forEach(p -> {
                try { Files.deleteIfExists(p); } catch (IOException ignored) {}
            });
        } catch (IOException ignored) {}
    }
}
