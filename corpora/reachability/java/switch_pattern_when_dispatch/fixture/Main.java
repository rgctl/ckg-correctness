package fixture;

public class Main {
    public record Pair(String head, int n) {}
    public static void handleText(String s) { System.out.println("Main.handleText"); }
    public static void handlePair(Pair p) { System.out.println("Main.handlePair"); }
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void dispatch(Object o) {
        switch (o) {
            case String s when !s.isEmpty() -> handleText(s);
            case Pair(String head, int n) when n > 0 -> handlePair(new Pair(head, n));
            default -> {}
        }
    }
    public static void main(String[] args) {
        dispatch("ok");
        dispatch(new Pair("a", 1));
    }
}
