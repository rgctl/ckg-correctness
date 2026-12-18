package fixture;

class Base {
    void work() {
        System.out.println("Base.work");
    }
}

class Sub extends Base {
    @Override
    void work() {
        System.out.println("Sub.work");
    }

    void runSuper() {
        Runnable r = super::work;
        r.run(); // @call super_ref
    }

    void runThis() {
        Runnable r = this::work;
        r.run(); // @call this_ref
    }
}

class Decoy {
    void work() {
        System.out.println("Decoy.work");
    }
}

public class Main {
    public static void main(String[] args) {
        Sub s = new Sub();
        s.runSuper();
        s.runThis();
    }
}
