package fixture;

import java.util.function.IntFunction;
import java.util.function.Supplier;

class Item { public Item() { System.out.println("Item.<init>"); } }
class Decoy { public Decoy() { System.out.println("Decoy.<init>"); } }

public class Main {
    public static Item make(Supplier<Item> factory) {
        return factory.get(); // @call ctor_cb
    }
    public static Item[] makeArray(IntFunction<Item[]> factory) {
        return factory.apply(2);
    }
    public static void main(String[] args) {
        make(Item::new);
        makeArray(Item[]::new);
    }
}
