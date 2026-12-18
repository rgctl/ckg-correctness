package fixture;

interface PureIface {
    int PURE = initPure();

    static int initPure() {
        System.out.println("PureIface.initPure");
        return 1;
    }

    void pureOp();
}

interface DefaultIface {
    int DEF = initDef();

    static int initDef() {
        System.out.println("DefaultIface.initDef");
        return 2;
    }

    default void defOp() {
        System.out.println("DefaultIface.defOp");
    }
}

class Parent {
    static {
        bootParent();
    }

    static void bootParent() {
        System.out.println("Parent.bootParent");
    }
}

class Child extends Parent implements PureIface, DefaultIface {
    static {
        bootChild();
    }

    static void bootChild() {
        System.out.println("Child.bootChild");
    }

    @Override
    public void pureOp() {
        System.out.println("Child.pureOp");
    }
}

public class Main {
    static void trigger() {
        Child c = new Child();
        c.defOp();
    }

    public static void main(String[] args) {
        trigger();
    }
}
