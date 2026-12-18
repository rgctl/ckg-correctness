package fixture;

interface Action {
    void execute();
}

enum Mode implements Action {
    FAST("fast"),
    SAFE("safe");

    final String tag;

    Mode(String tag) {
        this.tag = tag;
        register(tag);
    }

    static void register(String tag) {
        System.out.println("Mode.register:" + tag);
    }

    @Override
    public void execute() {
        System.out.println("Mode.execute:" + tag);
    }
}

class Decoy {
    public void execute() {
        System.out.println("Decoy.execute");
    }
}

public class Main {
    static void invoke(Action a) {
        a.execute();
    }

    public static void main(String[] args) {
        Action a = Mode.valueOf("FAST");
        invoke(a);
    }
}
