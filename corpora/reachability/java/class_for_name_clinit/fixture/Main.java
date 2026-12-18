package fixture;

class Plugin {
    static {
        boot();
    }

    static void boot() {
        System.out.println("Plugin.boot");
    }

    static void decoy() {
        System.out.println("Plugin.decoy");
    }
}

public class Main {
    static void load() throws Exception {
        Class.forName("fixture.Plugin");
    }

    public static void main(String[] args) throws Exception {
        load();
    }
}
