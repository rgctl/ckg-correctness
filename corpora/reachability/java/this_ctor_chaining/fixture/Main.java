package fixture;

class Config {
    Config() {
        this(42);
    }

    Config(int n) {
        init(n);
    }

    void init(int n) {
        System.out.println("Config.init");
    }

    void decoy() {
        System.out.println("Config.decoy");
    }
}

class Outer {
    void outerPing() {
        System.out.println("Outer.outerPing");
    }

    class Inner {
        void ping() {
            Outer.this.outerPing();
        }
    }
}

public class Main {
    public static void main(String[] args) {
        new Config();
        new Outer().new Inner().ping();
    }
}
