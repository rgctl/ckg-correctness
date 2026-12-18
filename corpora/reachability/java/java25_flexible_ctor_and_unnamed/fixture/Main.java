package fixture;

class Base {
    final int value;
    Base(int value) {
        this.value = value;
        System.out.println("Base.<init>");
    }
}

class Sub extends Base {
    static int validate(int n) {
        System.out.println("Sub.validate");
        return n > 0 ? n : 1;
    }
    Sub(int n) {
        int checked = validate(n);
        super(checked);
        System.out.println("Sub.<init>");
    }
}

public class Main {
    public record Box(String head, int ignored) {}
    public static void handleHead(String s) { System.out.println("Main.handleHead"); }
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void match(Object o) {
        switch (o) {
            case Box(String head, _) -> handleHead(head);
            default -> {}
        }
    }
    public static void main(String[] args) {
        new Sub(5);
        match(new Box("ok", 99));
    }
}
