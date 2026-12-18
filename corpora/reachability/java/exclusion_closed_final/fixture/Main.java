package fixture;

public final class Main {
    public static void leaf() { System.out.println("Main.leaf"); }
    public static void other() { System.out.println("Main.other"); }
    public static void entry() { leaf(); }
    public static void open(Runnable f) {
        f.run(); // @call open_cb
    }
    public static void supply() { open(Main::leaf); }
    public static void main(String[] args) {
        entry();
        supply();
    }
}
