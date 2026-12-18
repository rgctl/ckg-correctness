package fixture;

interface Left {
    default void ping() {
        System.out.println("Left.ping");
    }
}

interface Right {
    default void ping() {
        System.out.println("Right.ping");
    }
}

class Diamond implements Left, Right {
    @Override
    public void ping() {
        Left.super.ping();
    }
}

public class Main {
    public static void main(String[] args) {
        new Diamond().ping();
    }
}
