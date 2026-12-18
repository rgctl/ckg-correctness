// @contract CG-06_CONCURRENT_SPAWN
// @min_lang_version 8
// @constructs thread_spawn, static_method_call
// @assert CALL_EDGE(spawn_site, worker_decl)
// @assert NO_CALL_EDGE(spawn_site, decoy_decl)
package cpgspec;

import java.util.concurrent.atomic.AtomicInteger;

public class Cg06ConcurrentSpawn {
    private static void worker(AtomicInteger out) { // @site worker_decl
        out.set(1);
    }

    private static void decoy(AtomicInteger out) { // @site decoy_decl
        out.set(2);
    }

    public static int run() throws InterruptedException {
        AtomicInteger out = new AtomicInteger(0);
        Thread t = new Thread(() -> worker(out));
        t.start(); // @site spawn_site
        t.join();
        return out.get();
    }
}
