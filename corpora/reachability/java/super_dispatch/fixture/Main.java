package fixture;

class Base { public void work() { System.out.println("Base.work"); } }
class Sub extends Base {
    public void work() {
        System.out.println("Sub.work");
        super.work();
    }
}
class Leaf extends Sub { public void work() { System.out.println("Leaf.work"); } }

public class Main {
    public static void main(String[] args) { new Sub().work(); }
}
