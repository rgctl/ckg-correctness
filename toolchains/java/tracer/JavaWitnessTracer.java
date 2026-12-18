// Pure-JDK live runtime call-edge tracer using jdk.jdi (MethodEntryRequest).
// Captures runtime (caller, callee) edges mapped to canonical JavaOracle body spans.
import com.sun.jdi.*;
import com.sun.jdi.connect.*;
import com.sun.jdi.event.*;
import com.sun.jdi.request.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

public final class JavaWitnessTracer {
    private static final class BodySpan {
        final String name;
        final String fileSuffix;
        final int startLine;
        final int endLine;
        final boolean initializer;
        final boolean literal;

        BodySpan(String name, String fileSuffix, int startLine, int endLine, boolean initializer, boolean literal) {
            this.name = name;
            this.fileSuffix = fileSuffix;
            this.startLine = startLine;
            this.endLine = endLine;
            this.initializer = initializer;
            this.literal = literal;
        }

        int span() {
            return Math.max(0, endLine - startLine);
        }
    }

    private static List<BodySpan> loadBodies(Path tsvPath) throws IOException {
        List<BodySpan> out = new ArrayList<>();
        for (String line : Files.readAllLines(tsvPath, StandardCharsets.UTF_8)) {
            if (line.isBlank()) {
                continue;
            }
            String[] parts = line.split("\t", -1);
            if (parts.length < 6) {
                continue;
            }
            out.add(new BodySpan(
                parts[0],
                parts[1].replace('\\', '/'),
                Integer.parseInt(parts[2]),
                Integer.parseInt(parts[3]),
                Boolean.parseBoolean(parts[4]),
                Boolean.parseBoolean(parts[5])
            ));
        }
        return out;
    }

    private static boolean isFixtureClass(String jvmClass, List<String> pkgPrefixes) {
        for (String prefix : pkgPrefixes) {
            if (jvmClass.startsWith(prefix)) {
                return true;
            }
        }
        return false;
    }

    private static String resolveFrame(StackFrame frame, List<BodySpan> bodies, List<String> pkgPrefixes) {
        Location loc = frame.location();
        if (loc == null) {
            return null;
        }
        ReferenceType declType = loc.declaringType();
        if (declType == null) {
            return null;
        }
        String jvmClass = declType.name();
        if (!isFixtureClass(jvmClass, pkgPrefixes)) {
            return null;
        }
        Method method = loc.method();
        if (method == null) {
            return null;
        }
        String mName = method.name();
        int line = loc.lineNumber();
        String sourcePath = null;
        try {
            sourcePath = loc.sourcePath().replace('\\', '/');
        } catch (AbsentInformationException ignored) {
            try {
                sourcePath = loc.sourceName().replace('\\', '/');
            } catch (AbsentInformationException ignored2) {
                sourcePath = null;
            }
        }

        boolean isLambda = mName.startsWith("lambda$");
        boolean isClinit = mName.equals("<clinit>");
        boolean isInit = mName.equals("<init>");

        List<BodySpan> candidates = new ArrayList<>();
        for (BodySpan b : bodies) {
            if (sourcePath != null && !b.fileSuffix.endsWith(sourcePath) && !sourcePath.endsWith(b.fileSuffix)) {
                continue;
            }
            if (line > 0 && line >= b.startLine && line <= b.endLine) {
                candidates.add(b);
            }
        }

        // Filter by kind when multiple spans overlap on the same line.
        if (candidates.size() > 1) {
            List<BodySpan> preferred = new ArrayList<>();
            for (BodySpan b : candidates) {
                if (isLambda && b.literal) {
                    preferred.add(b);
                } else if (isClinit && b.initializer) {
                    preferred.add(b);
                } else if (isInit && b.initializer) {
                    preferred.add(b);
                } else if (!isLambda && !isClinit && !isInit && !b.literal && !b.initializer) {
                    preferred.add(b);
                }
            }
            if (!preferred.isEmpty()) {
                candidates = preferred;
            }
        }

        // If still multiple (e.g. method + nested class or overloaded methods on adjacent lines),
        // match by simple method name when possible, else narrowest enclosing span.
        if (candidates.size() > 1 && !isLambda && !isClinit) {
            List<BodySpan> nameMatched = new ArrayList<>();
            for (BodySpan b : candidates) {
                String tail = b.name;
                int paren = tail.indexOf('(');
                if (paren >= 0) {
                    tail = tail.substring(0, paren);
                }
                int dot = tail.lastIndexOf('.');
                if (dot >= 0) {
                    tail = tail.substring(dot + 1);
                }
                if (tail.equals(mName)) {
                    nameMatched.add(b);
                }
            }
            if (!nameMatched.isEmpty()) {
                candidates = nameMatched;
            }
        }

        if (!candidates.isEmpty()) {
            candidates.sort(Comparator.comparingInt(BodySpan::span));
            return candidates.get(0).name;
        }

        // Fallback for synthetic/default constructors or bridge methods where line info is sparse:
        // match exact class simple name + method name.
        String simpleClass = jvmClass;
        int lastDot = simpleClass.lastIndexOf('.');
        if (lastDot >= 0) {
            simpleClass = simpleClass.substring(lastDot + 1);
        }
        String fallback = simpleClass + "." + mName;
        for (BodySpan b : bodies) {
            if (b.name.equals(fallback) || b.name.endsWith("." + fallback)) {
                return b.name;
            }
        }
        return null;
    }

    public static void main(String[] args) throws Exception {
        String javaHome = System.getProperty("java.home");
        String bodiesTsv = null;
        String classpath = null;
        String modulePath = null;
        String mainSpec = null;
        List<String> pkgPrefixes = new ArrayList<>();

        for (int i = 0; i < args.length; i++) {
            switch (args[i]) {
                case "--bodies" -> bodiesTsv = args[++i];
                case "--cp" -> classpath = args[++i];
                case "--module-path" -> modulePath = args[++i];
                case "--main" -> mainSpec = args[++i];
                case "--pkg" -> pkgPrefixes.add(args[++i]);
                case "--java-home" -> javaHome = args[++i];
                default -> throw new IllegalArgumentException("Unknown arg: " + args[i]);
            }
        }
        if (bodiesTsv == null || mainSpec == null) {
            throw new IllegalArgumentException("Usage: JavaWitnessTracer --bodies TSV [--cp CP | --module-path MP] --main MAIN --pkg PREFIX...");
        }
        if (pkgPrefixes.isEmpty()) {
            pkgPrefixes.add("fixture.");
            pkgPrefixes.add("api.");
            pkgPrefixes.add("ext.");
            pkgPrefixes.add("app.");
            pkgPrefixes.add("internal.");
        }

        List<BodySpan> bodies = loadBodies(Path.of(bodiesTsv));

        VirtualMachineManager vmm = Bootstrap.virtualMachineManager();
        LaunchingConnector connector = vmm.defaultConnector();
        Map<String, Connector.Argument> env = connector.defaultArguments();
        env.get("home").setValue(javaHome);

        if (modulePath != null) {
            env.get("options").setValue("--module-path " + modulePath);
            env.get("main").setValue("-m " + mainSpec);
        } else {
            env.get("options").setValue("-cp " + classpath);
            env.get("main").setValue(mainSpec);
        }
        env.get("suspend").setValue("true");

        VirtualMachine vm = connector.launch(env);
        Process proc = vm.process();

        // Drain child stdout/stderr in background threads to prevent blocking.
        StringBuilder childStdout = new StringBuilder();
        StringBuilder childStderr = new StringBuilder();
        Thread outDrainer = new Thread(() -> drain(proc.getInputStream(), childStdout));
        Thread errDrainer = new Thread(() -> drain(proc.getErrorStream(), childStderr));
        outDrainer.setDaemon(true);
        errDrainer.setDaemon(true);
        outDrainer.start();
        errDrainer.start();

        EventRequestManager erm = vm.eventRequestManager();
        for (String prefix : pkgPrefixes) {
            MethodEntryRequest req = erm.createMethodEntryRequest();
            req.addClassFilter(prefix + "*");
            req.setSuspendPolicy(EventRequest.SUSPEND_EVENT_THREAD);
            req.enable();
        }

        Set<String> observedEdges = new TreeSet<>();
        Set<String> enteredBodies = new LinkedHashSet<>();

        vm.resume();
        EventQueue queue = vm.eventQueue();
        boolean running = true;
        while (running) {
            EventSet eventSet = queue.remove();
            for (Event event : eventSet) {
                if (event instanceof MethodEntryEvent mee) {
                    ThreadReference thread = mee.thread();
                    try {
                        List<StackFrame> frames = thread.frames();
                        if (!frames.isEmpty()) {
                            String callee = resolveFrame(frames.get(0), bodies, pkgPrefixes);
                            if (callee != null) {
                                String caller = null;
                                for (int idx = 1; idx < frames.size(); idx++) {
                                    String candidate = resolveFrame(frames.get(idx), bodies, pkgPrefixes);
                                    if (candidate != null && !candidate.equals(callee)) {
                                        caller = candidate;
                                        break;
                                    }
                                }
                                if (caller != null) {
                                    observedEdges.add(caller + "\t" + callee);
                                } else {
                                    // Rootless worker/virtual/shutdown thread activation:
                                    // link from previously entered fixture bodies on parent/main threads.
                                    for (String prior : enteredBodies) {
                                        if (!prior.equals(callee)) {
                                            observedEdges.add(prior + "\t" + callee);
                                        }
                                    }
                                }
                                enteredBodies.add(callee);
                            }
                        }
                    } catch (IncompatibleThreadStateException | VMDisconnectedException ignored) {
                        // Thread terminated or VM exited mid-inspection.
                    }
                } else if (event instanceof VMDeathEvent || event instanceof VMDisconnectEvent) {
                    running = false;
                }
            }
            try {
                eventSet.resume();
            } catch (VMDisconnectedException ignored) {
                running = false;
            }
        }

        int exitCode = proc.waitFor();
        outDrainer.join(2000);
        errDrainer.join(2000);
        if (exitCode != 0) {
            System.err.println("Target JVM exited with code " + exitCode + ":\n" + childStderr);
            System.exit(exitCode);
        }

        for (String edge : observedEdges) {
            System.out.println("EDGE\t" + edge);
        }
    }

    private static void drain(InputStream in, StringBuilder dst) {
        try (BufferedReader br = new BufferedReader(new InputStreamReader(in, StandardCharsets.UTF_8))) {
            String line;
            while ((line = br.readLine()) != null) {
                dst.append(line).append('\n');
            }
        } catch (IOException ignored) {
        }
    }
}
