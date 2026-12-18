package fixture;

public class Main {
    public static void target() { System.out.println("Main.target"); }
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void invoke(Runnable cb) {
        cb.run(); // @call invoke_cb
    }
    public static void main(String[] args) {
        invoke(() -> target());
    }
}
