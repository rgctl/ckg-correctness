package fixture;

public class Main {
    public static void pick(Object x) { System.out.println("Main.pick(Object)"); }
    public static void pick(String s) { System.out.println("Main.pick(String)"); }
    public static void pick(String... many) { System.out.println("Main.pick(String...)"); }
    public static void callExact() { pick("hi"); }
    public static void callVarargs() { pick("a", "b"); }
    public static void main(String[] args) {
        callExact();
        callVarargs();
    }
}
