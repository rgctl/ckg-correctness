package fixture;

interface Runner {
    default void run() {
        System.out.println("Runner.run");
    }
}

class Base {
    public void run() {
        System.out.println("Base.run");
    }
}

class Sub extends Base implements Runner {}

class Decoy {
    public void run() {
        System.out.println("Decoy.run");
    }
}

public class Main {
    static void invoke(Runner r) {
        r.run();
    }

    public static void main(String[] args) {
        invoke(new Sub());
    }
}
