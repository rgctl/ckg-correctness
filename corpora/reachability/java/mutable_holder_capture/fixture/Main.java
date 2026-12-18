package fixture;

import java.util.concurrent.atomic.AtomicReference;

public class Main {
    static void initial() {
        System.out.println("Main.initial");
    }

    static void updatedArray() {
        System.out.println("Main.updatedArray");
    }

    static void updatedAtomic() {
        System.out.println("Main.updatedAtomic");
    }

    static void decoy() {
        System.out.println("Main.decoy");
    }

    static void runArray() {
        Runnable[] slot = new Runnable[] { Main::initial };
        Runnable rebind = () -> slot[0] = Main::updatedArray;
        rebind.run();
        slot[0].run(); // @call holder_cb
    }

    static void runAtomic() {
        AtomicReference<Runnable> ref = new AtomicReference<Runnable>(Main::initial);
        Runnable rebind = () -> ref.set(Main::updatedAtomic);
        rebind.run();
        ref.get().run(); // @call atomic_cb
    }

    public static void main(String[] args) {
        runArray();
        runAtomic();
    }
}
