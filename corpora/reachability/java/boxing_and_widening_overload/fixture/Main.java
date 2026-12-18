package fixture;

public class Main {
    static void pick(long x) {
        System.out.println("Main.pick(long)");
    }

    static void pick(Integer x) {
        System.out.println("Main.pick(Integer)");
    }

    static void pick(Number x) {
        System.out.println("Main.pick(Number)");
    }

    static void callPrimitive(int v) {
        pick(v);
    }

    static void callBoxed(Integer v) {
        pick(v);
    }

    public static void main(String[] args) {
        callPrimitive(7);
        callBoxed(Integer.valueOf(7));
    }
}
