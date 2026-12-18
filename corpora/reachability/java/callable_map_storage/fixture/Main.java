package fixture;

import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.atomic.AtomicReference;

public class Main {
    public static void storedTarget() { System.out.println("Main.storedTarget"); }
    public static void updatedTarget() { System.out.println("Main.updatedTarget"); }
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void dispatch(Map<String, Runnable> m, String k) {
        m.get(k).run(); // @call map_cb
    }
    public static void runBox(AtomicReference<Runnable> box) {
        box.get().run(); // @call box_cb
    }
    public static void main(String[] args) {
        Map<String, Runnable> actions = new HashMap<>();
        actions.put("go", Main::storedTarget);
        dispatch(actions, "go");
        AtomicReference<Runnable> box = new AtomicReference<>(Main::decoy);
        box.set(Main::updatedTarget);
        runBox(box);
    }
}
