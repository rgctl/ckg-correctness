package fixture;

import java.util.concurrent.CompletableFuture;

public class Main {
    public static int supply() { System.out.println("Main.supply"); return 5; }
    public static int thenStep(int v) { System.out.println("Main.thenStep"); return v + 1; }
    public static int decoy(int v) { System.out.println("Main.decoy"); return 0; }
    public static int runAsync() {
        return CompletableFuture.supplyAsync(Main::supply).thenApply(Main::thenStep).join();
    }
    public static void main(String[] args) { runAsync(); }
}
