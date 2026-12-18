package fixture;

interface Tool {
    default void entry() {
        helper();
    }

    private void helper() {
        System.out.println("Tool.helper");
    }

    private void decoy() {
        System.out.println("Tool.decoy");
    }

    static void util() {
        System.out.println("Tool.util");
    }
}

class Impl implements Tool {
    static void util() {
        System.out.println("Impl.util");
    }
}

public class Main {
    static void callEntry(Tool t) {
        t.entry();
    }

    static void callStatic() {
        Tool.util();
    }

    public static void main(String[] args) {
        callEntry(new Impl());
        callStatic();
    }
}
