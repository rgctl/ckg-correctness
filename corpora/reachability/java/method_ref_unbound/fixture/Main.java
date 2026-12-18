package fixture;

import java.util.function.Function;

class Worker { public int work() { System.out.println("Worker.work"); return 1; } }
class Decoy { public int work() { System.out.println("Decoy.work"); return 2; } }

public class Main {
    public static int apply(Function<Worker, Integer> fn, Worker w) {
        return fn.apply(w); // @call unbound_cb
    }
    public static void main(String[] args) {
        apply(Worker::work, new Worker());
    }
}
