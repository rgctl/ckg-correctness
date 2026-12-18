package fixture;

import java.util.ServiceLoader;

public class Main {
    public static void discover() {
        for (Plugin p : ServiceLoader.load(Plugin.class)) {
            p.execute();
        }
    }
    public static void main(String[] args) { discover(); }
}
