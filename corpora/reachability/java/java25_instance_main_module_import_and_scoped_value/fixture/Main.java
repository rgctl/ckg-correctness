package fixture;

import module java.base;

class Base {
    Base() {
        onBaseInit();
    }

    void onBaseInit() {
        System.out.println("Base.onBaseInit");
    }
}

class Sub extends Base {
    final int normalized;

    Sub(int raw) {
        this.normalized = sanitize(raw);
        super();
    }

    static int sanitize(int raw) {
        System.out.println("Sub.sanitize");
        return raw > 0 ? raw : 1;
    }

    @Override
    void onBaseInit() {
        recordInit(this.normalized);
    }

    static void recordInit(int v) {
        System.out.println("Sub.recordInit:" + v);
    }
}

public class Main {
    static final ScopedValue<String> TAG = ScopedValue.newInstance();

    void scopedTask() {
        List<String> items = List.of(TAG.get());
        System.out.println("Main.scopedTask:" + items.getFirst());
    }

    void decoy() {
        System.out.println("Main.decoy");
    }

    void runAll() {
        new Sub(9);
        ScopedValue.where(TAG, "jdk25").run(this::scopedTask);
    }

    void main() {
        runAll();
    }
}
