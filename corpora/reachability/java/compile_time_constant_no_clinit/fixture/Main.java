package fixture;

class ConstHolder {
    static final int CONST = 42;

    static {
        boot();
    }

    static void boot() {
        System.out.println("ConstHolder.boot");
    }
}

class LiveHolder {
    static final int LIVE = initVal();

    static {
        boot();
    }

    static int initVal() {
        System.out.println("LiveHolder.initVal");
        return 7;
    }

    static void boot() {
        System.out.println("LiveHolder.boot");
    }
}

public class Main {
    static int readConst() {
        return ConstHolder.CONST;
    }

    static int readLive() {
        return LiveHolder.LIVE;
    }

    public static void main(String[] args) {
        int a = readConst();
        int b = readLive();
        System.out.println("sum=" + (a + b));
    }
}
