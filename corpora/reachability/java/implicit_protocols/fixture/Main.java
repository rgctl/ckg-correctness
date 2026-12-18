package fixture;

import java.util.HashMap;
import java.util.Iterator;
import java.util.Map;

class Bag implements Iterable<String> {
    public Iterator<String> iterator() {
        System.out.println("Bag.iterator");
        return new java.util.ArrayList<String>().iterator();
    }
}
class Item {
    public String toString() { System.out.println("Item.toString"); return "item"; }
}
class Key {
    public int hashCode() { System.out.println("Key.hashCode"); return 7; }
    public boolean equals(Object o) { return o instanceof Key; }
}

public class Main {
    public static void decoy() { System.out.println("Main.decoy"); }
    public static void loop(Bag bag) {
        for (String s : bag) { if (s == null) decoy(); }
    }
    public static String concat(Item item) { return "v=" + item; }
    public static void lookup(Key k) {
        Map<Key, Integer> m = new HashMap<>();
        m.put(k, 1);
    }
    public static void main(String[] args) {
        loop(new Bag());
        concat(new Item());
        lookup(new Key());
    }
}
