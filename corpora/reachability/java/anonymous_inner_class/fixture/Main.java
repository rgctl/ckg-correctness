package fixture;

public class Main {
    public static void target() { System.out.println("Main.target"); }
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void invoke(Runnable r) {
        r.run(); // @call anon_cb
    }
    public static void main(String[] args) {
        invoke(new Runnable() {
            public void run() {
                System.out.println("Main$1.run");
                target();
            }
        });
    }
}
