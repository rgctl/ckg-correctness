package fixture;

public class Main {
    public static void returnedTarget() { System.out.println("Main.returnedTarget"); }
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void invoke(Runnable cb) {
        cb.run(); // @call ext_cb
    }
    public static void main(String[] args) { invoke(Supplier.supply()); }
}
