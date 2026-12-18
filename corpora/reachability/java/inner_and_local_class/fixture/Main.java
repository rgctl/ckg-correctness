package fixture;

interface Runner { void run(); }
class Decoy { public void run() { System.out.println("Decoy.run"); } }

class Outer {
    void helper() { System.out.println("Outer.helper"); }
    class Inner {
        void run() {
            System.out.println("Outer.Inner.run");
            Outer.this.helper();
        }
    }
    Runner build() {
        class LocalTask implements Runner {
            public void run() { System.out.println("Outer.build$LocalTask.run"); }
        }
        return new LocalTask();
    }
}

public class Main {
    public static void invoke(Runner r) { r.run(); }
    public static void main(String[] args) {
        Outer o = new Outer();
        o.new Inner().run();
        invoke(o.build());
    }
}
