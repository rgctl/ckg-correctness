package fixture;

public final class Main {
    public static void target() { System.out.println("Main.target"); }
    public static void invoke() { target(); }
    public static void main(String[] args) { invoke(); }
}
