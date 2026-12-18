package fixture;

class Base { public static void tag() { System.out.println("Base.tag"); } }
class Sub extends Base { public static void tag() { System.out.println("Sub.tag"); } }

public class Main {
    @SuppressWarnings("static-access")
    public static void invoke(Base b) { b.tag(); }
    public static void main(String[] args) { invoke(new Sub()); }
}
