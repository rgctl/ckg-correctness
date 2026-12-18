package fixture;

class Worker { public void run() { System.out.println("Worker.run"); } }

public class Main {
    public static void target() { System.out.println("Main.target"); }
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void runStatic(Runnable r) {
        r.run(); // @call static_cb
    }
    public static void runBound(Runnable r) {
        r.run(); // @call bound_cb
    }
    public static void main(String[] args) {
        runStatic(Main::target);
        Worker w = new Worker();
        runBound(w::run);
    }
}
