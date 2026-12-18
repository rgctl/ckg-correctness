package fixture;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public class Main {
    public static void threadWork() { System.out.println("Main.threadWork"); }
    public static void execWork() { System.out.println("Main.execWork"); }
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void spawn() throws InterruptedException {
        Thread t = new Thread(Main::threadWork);
        t.start();
        t.join();
    }
    public static void submit() throws Exception {
        ExecutorService pool = Executors.newSingleThreadExecutor();
        try {
            pool.submit(Main::execWork).get();
        } finally {
            pool.shutdown();
        }
    }
    public static void main(String[] args) throws Exception {
        spawn();
        submit();
    }
}
