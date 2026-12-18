package fixture;

abstract class Box<T> { public abstract void put(T item); }
class StringBox extends Box<String> {
    public void put(String item) { System.out.println("StringBox.put"); }
}
class DecoyBox { public void put(Integer x) { System.out.println("DecoyBox.put"); } }

public class Main {
    public static void invoke(Box<String> b) { b.put("ok"); }
    public static void main(String[] args) { invoke(new StringBox()); }
}
