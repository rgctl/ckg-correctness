package fixture;

interface Marker {}

public class Main {
    static void target() {
        System.out.println("Main.target");
    }

    static void decoy() {
        System.out.println("Main.decoy");
    }

    static void invoke() {
        Runnable r = (Runnable & Marker) () -> target();
        r.run(); // @call cast_cb
    }

    public static void main(String[] args) {
        invoke();
    }
}
