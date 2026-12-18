package fixture;

class Holder {
    static int INIT = initField();
    static { boot(); }
    static int initField() { System.out.println("Holder.initField"); return 1; }
    static void boot() { System.out.println("Holder.boot"); }
    static void decoy() { System.out.println("Holder.decoy"); }
}

public class Main {
    public static void main(String[] args) {
        if (Holder.INIT < 0) Holder.decoy();
    }
}
