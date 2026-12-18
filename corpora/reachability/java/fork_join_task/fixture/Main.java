package fixture;

import java.util.concurrent.ForkJoinPool;
import java.util.concurrent.RecursiveTask;

class WorkTask extends RecursiveTask<Integer> {
    protected Integer compute() {
        System.out.println("WorkTask.compute");
        return 1;
    }
}

public class Main {
    public static void decoy() { System.out.println("Main.decoy"); }
    public static int runPool() {
        ForkJoinPool pool = new ForkJoinPool(1);
        try {
            return pool.invoke(new WorkTask());
        } finally {
            pool.shutdown();
        }
    }
    public static void main(String[] args) { runPool(); }
}
