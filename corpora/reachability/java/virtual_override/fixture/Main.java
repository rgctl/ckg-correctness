package fixture;

class Base { public void work() { System.out.println("Base.work"); } }
class Sub extends Base { public void work() { System.out.println("Sub.work"); } }
class UnusedSub extends Base { public void work() { System.out.println("UnusedSub.work"); } }
class Unrelated { public void work() { System.out.println("Unrelated.work"); } }

public class Main {
    public static void invoke(Base b) { b.work(); }
    public static void main(String[] args) {
        invoke(new Base());
        invoke(new Sub());
    }
}
