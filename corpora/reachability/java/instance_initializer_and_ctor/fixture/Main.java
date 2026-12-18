package fixture;

class Parent {
    Parent() { System.out.println("Parent.<init>"); }
}
class Child extends Parent {
    int f = fieldInit();
    { initBlock(); }
    Child() {
        super();
        System.out.println("Child.<init>");
    }
    int fieldInit() { System.out.println("Child.fieldInit"); return 1; }
    void initBlock() { System.out.println("Child.initBlock"); }
    void decoy() { System.out.println("Child.decoy"); }
}

public class Main {
    public static void main(String[] args) { new Child(); }
}
