package fixture;

class Base {
    private void secret() {
        System.out.println("Base.secret");
    }

    void invoke() {
        secret();
    }
}

class Sub extends Base {
    private void secret() {
        System.out.println("Sub.secret");
    }

    void subOnly() {
        secret();
    }
}

public class Main {
    public static void main(String[] args) {
        Base b = new Sub();
        b.invoke();
    }
}
