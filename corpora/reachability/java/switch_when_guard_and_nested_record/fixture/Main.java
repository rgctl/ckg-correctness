package fixture;

record Pair(String head, int count) {}

record Box(Pair inner) {}

public class Main {
    static boolean check(String s) {
        System.out.println("Main.check");
        return !s.isEmpty();
    }

    static void handle(String s) {
        System.out.println("Main.handle");
    }

    static void decoy() {
        System.out.println("Main.decoy");
    }

    static void dispatch(Object o) {
        switch (o) {
            case Box(Pair(String s, _)) when check(s) -> handle(s);
            default -> {}
        }
    }

    public static void main(String[] args) {
        dispatch(new Box(new Pair("ok", 1)));
    }
}
