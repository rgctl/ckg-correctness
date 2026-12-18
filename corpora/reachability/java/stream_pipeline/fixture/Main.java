package fixture;

import java.util.stream.Stream;

public class Main {
    public static int transform(int x) { System.out.println("Main.transform"); return x + 1; }
    public static void consume(int x) { System.out.println("Main.consume"); }
    public static void decoy(int x) { System.out.println("Main.decoy"); }
    public static void process() {
        Stream.of(1).map(Main::transform).forEach(Main::consume);
    }
    public static void main(String[] args) { process(); }
}
