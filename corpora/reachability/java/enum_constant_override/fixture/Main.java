package fixture;

enum Op {
    ADD { public int apply(int a, int b) { System.out.println("Op$ADD.apply"); return a + b; } },
    SUB { public int apply(int a, int b) { System.out.println("Op$SUB.apply"); return a - b; } };
    public abstract int apply(int a, int b);
}
class Decoy { public int apply(int a, int b) { System.out.println("Decoy.apply"); return 0; } }

public class Main {
    public static int invoke(Op op) { return op.apply(3, 2); }
    public static void main(String[] args) {
        invoke(Op.ADD);
        invoke(Op.SUB);
    }
}
